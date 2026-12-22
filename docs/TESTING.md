# Testing

LAFLIX has five layers of verification: Rust unit/integration tests, frontend typecheck + Vitest, an optional Playwright-based UI audit, an E2E playback flow script, and an interactive UI flow script. This document covers how to run each and what was actually verified live versus unit-tested.

## 1. Rust workspace tests

```bash
cargo test --workspace --exclude laflix-desktop --locked
```

- The Tauri shell (`laflix-desktop`) is excluded because compiling it requires `frontend/dist` (embedded via `tauri::generate_context!()`) and platform WebKit libraries. Build the frontend first and run `cargo check -p laflix-desktop` separately if you want to verify the shell.
- Integration tests live in `crates/laflix-addons/tests/addons.rs`, `crates/laflix-metadata/tests/engine.rs` and `tests/integration/tests/api_flow.rs` (package `laflix-it`, a black-box HTTP flow against a mock Stremio add-on on loopback); everything else is unit tests beside the code. Network tests use loopback mock servers or synthetic payloads, never live third-party services (the one exception is an optional manual example under `crates/laflix-metadata/examples/live_cinemeta.rs`).

### Test inventory (approximate, on the 0.1.0 branch)

| Crate | Tests | Focus |
| --- | ---: | --- |
| `laflix-security` | 32 | token generation, constant-time equality, AES-256-GCM seal/open/tamper, key files & permissions, URL policy, forbidden IP ranges, DNS policy, redirect rules, guarded client, capped streaming, path confinement, filename sanitisation |
| `laflix-subtitles` | 29 | format detection, SRT/VTT/ASS/SSA parsing, cue ordering, WebVTT conversion, 8 MiB cap |
| `laflix-database` | 12 | migrations, settings, library, progress, history, collections, cache, backup export/import, storage report |
| `laflix-torrent` | 37 | info-hash parsing (hex/base32/magnet/v2 rejection), file selection, media extensions/content types, range parsing, bridge auth/status codes/headers, file-stream ranges, engine lifecycle and registry |
| `laflix-player` | 46 | mpv discovery order per platform, version parsing, spawn args, IPC endpoints, handshake/observe, property/event state, load command sequence, errors, command/load timeouts, shutdown, line cap |
| `laflix-providers` | 62 | DirectUrl validation/matching/templates/modes, LocalLibrary validation/scan limits/filename matching (years, tokens, episodes, symlinks, depth, caps), add-on stream normalisation, ProviderRegistry ordering, language helpers |
| `laflix-resolver` | 21 | capabilities, compatibility notes, scoring terms, dedupe, recommendation rules, deterministic ordering, tie-breaks |
| `laflix-addons` | 34 | manifest URL normalisation, manifest validation limits, resource URLs/extra encoding, stream/subtitle parsing, catalog/meta/search/discovery normalisation, client caps & permissions, manager install/update/health, registry filtering/ordering/verification |
| `laflix-metadata` | 19 | cache keys, filters, search merge/completeness, meta fallback merge, catalog resolution, timeouts, discover extras |
| `laflix-api` | 8 | settings validation/normalisation, upload-cap forcing, player helpers, provider header sealing/opening (round-trip, idempotence, wrong key, legacy plaintext) |
| `laflix-it` (integration) | 4 | auth + bootstrap + empty home, add-on install/health/permission/disable/remove, catalog/meta/search/streams/subtitles, library/collections/progress/settings validation/providers/backup/storage/privacy reset, SSRF block for loopback add-ons when opt-in is off |

This is why the README says **"300+ Rust tests"** — the counts above sum to 304 on the 0.1.0 branch. Exact counts change as tests are added; run `cargo test --workspace --exclude laflix-desktop` for the authoritative number on your checkout. The frontend suite adds Vitest component/unit tests under `frontend/src/test/` (37 tests in 4 files at 0.1.0: formatting helpers, API bootstrap/request behaviour, brand/controls/poster-card/rows, and source/episode helpers).

Useful focused runs:

```bash
cargo test -p laflix-security
cargo test -p laflix-torrent -- --nocapture
cargo test -p laflix-player discover
cargo test -p laflix-api
cargo test -p laflix-resolver
```

## 2. Frontend typecheck, tests and build

```bash
npm --prefix frontend run typecheck   # tsc --noEmit
npm --prefix frontend test            # vitest run
npm --prefix frontend run build       # tsc --noEmit && vite build -> frontend/dist
```

- Vitest is configured in `frontend/vite.config.ts` with `environment: 'jsdom'`, globals enabled, `setupFiles: ['./src/test/setup.ts']` (Testing Library matchers + cleanup) and CSS disabled.
- Test files are `frontend/src/**/*.test.ts(x)`. Existing tests include API client/bootstrap logic (`src/test/api.test.ts`), utility functions (`src/test/utils.test.ts`), player/source logic and component tests under `src/test/` and `src/` being extended. Treat `npm test` output as the source of truth for counts; this document deliberately does not hard-code them.
- `frontend/package.json` also exposes `npm run test:watch` and `npm run preview` (port 4173, strict).

## 3. UI audit (`frontend/scripts/ui-audit.mjs`)

A Playwright-core script that visits every page, captures a screenshot and records console errors, page errors and failed requests into `frontend/.ui-audit/report.json` (plus PNGs).

**Requirements:** the dev stack must be running — API (`laflix-server` with data in `<repo>/.laflix-dev` or matching `LAFLIX_DATA_DIR`) and Vite at `http://127.0.0.1:5173` — and a Chromium/Chrome binary.

```bash
cd frontend
node scripts/ui-audit.mjs                                   # defaults: baseUrl http://127.0.0.1:5173, outDir ./.ui-audit
node scripts/ui-audit.mjs http://127.0.0.1:5173 some/dir    # custom base URL / output directory
```

Environment variables:

| Variable | Meaning |
| --- | --- |
| `CHROME_PATH` | Explicit Chrome/Chromium executable. Otherwise the script searches `%LOCALAPPDATA%\ms-playwright\chromium-*` (Windows) for `chrome-win64/chrome.exe` etc. On Linux/macOS without `CHROME_PATH`, `chromium.launch()` falls back to Playwright's own discovery (no bundled browser is installed by this repo). |
| `LAFLIX_AUDIT_TARGETS` | JSON array overriding the default page list: `[{ "name": "home", "urlPath": "/", "waitMs": 5000, "viewport": { "width": 1440, "height": 900 }, "settleMs": 600 }]`. An `action` function is supported in code but cannot be expressed in env JSON. |

Default targets: `home`, `home-mobile` (390×844), `discover`, `movies`, `series`, `anime`, `search-idle`, `search-matrix` (`/search?q=matrix`), `details-movie` (`tt0816692`), `details-series` (`tt0944947`), `library`, `addons`, `addons-browse`, `settings`, `player`.

Notes:

- Targets that depend on live add-ons (`details-*`, `search-matrix`, `home` rows) need Cinemeta (or another metadata add-on) installed and reachable; otherwise those pages legitimately render empty/error states.
- The script always exits `0`; read the console output or `report.json`. Failed requests containing `api_not_running` are filtered from the summary.
- `addons-browse` opens `/addons?tab=browse`, which triggers a live registry build (can take several seconds; default `waitMs: 9000`). The screenshot `addons-browse.png` often shows loading skeletons, which is why the README uses `addons.png` instead.

## 4. End-to-end playback flow (`frontend/scripts/e2e-flow.mjs`)

Exercises the full path: Details → Play → Source picker → Player page → pause/resume/seek/volume → stats panel → stop → persisted progress/history → Home Continue Watching → Library Watching → watchlist toggle.

**Requirements:**

1. Backend and Vite dev server running (see `scripts/dev.*`).
2. Backend data directory at `<repo>/.laflix-dev` by default (or set `LAFLIX_DEV_DIR` to the data directory). The script reads `dev-port` and `dev-token` from there to call the API directly.
3. **mpv installed** and discovered by the backend at startup.
4. A **DirectUrl provider** configured for `tt0816692` (Interstellar) that returns a playable source (the flow was verified with an HLS `.m3u8` URL). The backend's resolver must be able to recommend it (mpv available). In practice this means a provider record with either an `entries` match on `tt0816692` or a template that resolves to a valid URL.
5. A Chromium/Chrome binary (`CHROME_PATH` or Playwright cache as above).
6. For the "resumed from saved position" check, `tt0816692` needs saved progress > 0 and `playback.resumeBehavior` must not be `never` (the flow itself saves progress on its previous run, so run once without that expectation or seed progress via `PUT /api/progress`).

```bash
cd frontend
node scripts/e2e-flow.mjs                         # base http://127.0.0.1:5173
node scripts/e2e-flow.mjs http://127.0.0.1:5173
```

Environment: `LAFLIX_DEV_DIR` (default `../.laflix-dev` resolved from `frontend/`), `CHROME_PATH`. Output screenshots (`e2e-01-details.png` … `e2e-08-library-watching.png`, `e2e-failure.png` on failure) go to `frontend/.ui-audit/`. Exit code `0` when all checks pass, `1` otherwise.

The flow asserts, among other things:

- the Source picker dialog appears after clicking Play;
- navigation reaches `/player` and `GET /api/player` shows an active session using mpv;
- pause stops playback, resume advances the position, `Shift+ArrowRight` seeks ~30 s, `ArrowDown` lowers volume;
- the stats panel shows real engine/dropped-frame data;
- leaving the player stops the session and persists progress ≥ 30 s, and appends watch history;
- Home shows Continue Watching and Library → Watching lists the title;
- adding to watchlist shows it in `/api/library?tab=watchlist`;
- no uncaught page errors.

### Interactive UI flow (`frontend/scripts/e2e-ui.mjs`)

Exercises the non-player surfaces against the live backend and registry:

1. **Add-on Store** — opens `/addons?tab=browse`, waits for the live registry cards, searches for “YouTube”, installs it from its registry card, confirms `GET /api/addons` grew and shows the record, then removes it from the Installed tab through the confirmation modal and confirms it is gone.
2. **Settings** — toggles *Resume last session* in General, saves through the sticky “Save changes” bar, verifies `GET /api/settings` persisted `general.resumeLastSession = true`, then toggles it back and saves again. Captures Appearance, Streaming and Storage section screenshots.
3. **Search** — types `dune` into the search box, presses Enter, and asserts live results render.
4. **Collections** — creates a collection via the New collection modal, verifies it through `GET /api/collections`, opens it and deletes it through the confirm modal, verifying removal through the API.
5. **TV mode** — loads `/?tv=1`, confirms `data-tv="true"`, sends D-pad arrow keys and asserts focus moved to an interactive element (observed on the hero “More Info” button).
6. No uncaught page errors.

```bash
cd frontend
node scripts/e2e-ui.mjs            # base http://127.0.0.1:5173 (or pass a URL)
```

It needs the backend (with the add-on registry reachable), the Vite dev server, four curated add-ons installed, and `dev-port`/`dev-token` in `.laflix-dev` (or `LAFLIX_DEV_DIR`). Screenshots go to `frontend/.ui-audit/ui-*.png`. The script leaves the backend close to its starting state (the test collection and the temporary YouTube install are removed; settings are restored).

## 5. What was verified live vs. unit-tested vs. not verified

Verified against live services / real processes on the development machine (Windows, Rust 1.100.1, Node 24, mpv 0.42.0 via `LAFLIX_MPV_PATH`):

- **Cinemeta** (installed from the curated registry): catalogs, meta detail, episode lists and search; cached Home composed 13 dynamic rows.
- **OpenSubtitles v3**: 463 subtitle tracks listed for a title; automatic pickup during a live session fetched an English SRT, converted it to WebVTT (`tt0816692-6080089.vtt`, ~128 KB) and attached it to mpv as a selected external subtitle track.
- **Add-on registry**: 54 live-verified entries (3 curated + official/community `addon_catalog` results); API cache returned in ~2 ms after the first ~14 s fetch; UI install/remove of “YouTube” exercised through the real registry card and confirmation modal.
- **DirectUrl provider → mpv HLS playback**: session start, pause/resume, keyboard seek (±10/30 s), volume, speed, mute, aspect override, stats panel, progress persistence and watch-history append (`e2e-flow.mjs`, all checks passed).
- **Torrent playback from a live public-domain swarm**: the *House on Haunted Hill* (1959) magnet from the Public Domain Movies add-on resolved metadata in ~1.1 s, selected its 1080p MP4, played through the localhost range bridge in mpv while reaching 32.6% (413 MB) at ~33 MB/s with 10 peers and 0 B/s upload; `stop` removed the torrent, cleaned partial files (0 left) and persisted progress + history.
- **LocalLibrary provider** via the API: matched `Interstellar.2014.1080p.BluRay.mp4`, matched `Game.of.Thrones.S01E01.1080p.mkv` for S01E01 and rejected it for S01E02.
- **Tauri 2 desktop shell**: `cargo build -p laflix-desktop` produced `laflix.exe`; launching it opened the “LAFLIX” window, rendered the onboarding UI, invoked `api_bootstrap`, and the webview successfully requested `/api/home` and `/api/settings` from the local API.
- **UI pages** render with zero console errors in `ui-audit.mjs` (15 page targets) and the interactive `e2e-ui.mjs` flow passed.
- **Rust and frontend suites**: 304 Rust tests, 37 Vitest tests, `tsc --noEmit` clean, `vite build` clean.
- **Rest of the stack as exercised by unit/integration tests**: add-on client/manager/registry parsing, metadata engine, resolver, providers, torrent engine/bridge, player discovery/IPC (fake-mpv duplex streams), subtitles parser, database, security primitives and the black-box API integration suite.

Not verified live in this environment (flagged honestly):

- **Tauri installer bundling** (`npx @tauri-apps/cli@2 build` — NSIS/MSI/dmg/deb/AppImage); only `cargo build -p laflix-desktop` and a direct launch of the debug binary were run. CI defines `cargo check -p laflix-desktop` after building the frontend.
- **Android TV shell** (`apps/android/`) — never compiled or run (no Android SDK in this environment); the JNI native library does not exist yet.
- **Third-party stream add-ons driven through the live UI** — the live playback check used a DirectUrl provider and a public-domain magnet surfaced through the API; WatchHub returned no results in this region.
- **Registry entries beyond what the installed add-on exposed during the live check** — the registry only lists what its live verification fetch could reach; WatchHub depends on region.
- **`/api/subtitles/convert` called against a remote URL** — it shares the parse/convert logic verified by auto-pickup and unit tests.
- **macOS and Linux runtime behavior** — tests are written to be platform-neutral and CI runs them on all three OSes, but live verification here was on Windows only.

## 6. CI (`.github/workflows/ci.yml`)

| Job | Runner | What it does |
| --- | --- | --- |
| `frontend` | `ubuntu-latest` | checkout → Node 20 (`cache: npm`, `frontend/package-lock.json`) → `npm ci` in `frontend` → `typecheck` → `test` → `build`. |
| `rust` | matrix: `ubuntu-latest`, `windows-latest`, `macos-latest` | checkout → stable Rust toolchain → `Swatinem/rust-cache@v2` → `cargo test --workspace --exclude laflix-desktop --locked`. |
| `desktop-check` | `ubuntu-latest` | installs Tauri Linux system libraries, Node 20, stable Rust, builds the frontend (`npm ci && npm run build`), then `cargo check -p laflix-desktop --locked` so `frontend/dist` exists for `tauri::generate_context!()`. |

The Windows and macOS jobs do not build the Tauri shell because the system WebView libraries/tooling differ; `desktop-check` proves the shell crate type-checks on Linux.
