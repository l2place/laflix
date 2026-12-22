# Development Guide

Everything you need to build, run and debug LAFLIX locally. For testing specifics see [`TESTING.md`](TESTING.md); for architecture see [`ARCHITECTURE.md`](ARCHITECTURE.md).

## 1. Prerequisites

| Tool | Version | Notes |
| --- | --- | --- |
| Rust (rustc + cargo) | stable **1.80+** (tested on 1.100.1) | Install via [rustup.rs](https://rustup.rs/). |
| Node.js | **20+** (tested on 24) | Includes npm. |
| npm | ships with Node | Used for the frontend workspace. |
| C/C++ build tools | platform default | Needed by some Rust crates (ring, SQLx/libsqlite3-sys, etc.). |
| Tauri OS prerequisites | Tauri 2 | Only needed for the desktop shell. See per-OS below and the [official docs](https://v2.tauri.app/start/prerequisites/). |
| mpv | **0.37+** recommended | Optional for building/tests; required for real playback. Not bundled. |
| Python + Pillow | optional | Only for `scripts/gen_icon.py`. |

### Windows

- **Microsoft C++ Build Tools** with the "Desktop development with C++" workload (or Visual Studio with the C++ toolset).
- **WebView2 Runtime** — preinstalled on Windows 10/11; otherwise install the Evergreen runtime.
- Rust toolchain via rustup (default host `x86_64-pc-windows-msvc`).
- FFmpeg/FFprobe (embedded playback): `winget install Gyan.FFmpeg`, `brew install ffmpeg`, or `apt install ffmpeg`; or point `LAFLIX_FFMPEG_PATH` / `LAFLIX_FFPROBE_PATH` at portable binaries.
- mpv (optional external engine): `winget install mpv`, `scoop install mpv`, `choco install mpv`, or unpack a build and set `LAFLIX_MPV_PATH`.

### macOS

- `xcode-select --install` (Xcode Command Line Tools).
- Rust via rustup; Node via the official installer, Homebrew or a version manager.
- mpv: `brew install mpv`.

### Linux (Debian/Ubuntu example)

```bash
sudo apt-get update
sudo apt-get install -y build-essential curl wget file libssl-dev \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf \
  libappindicator3-dev
# Rust: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
# Node 20+: via nodesource, nvm or your distro
# mpv: sudo apt-get install -y mpv
```

(Fedora, Arch and others: install the equivalent WebKitGTK 4.1 / appindicator / rsvg / patchelf packages from the Tauri prerequisites page.)

## 2. First setup

```powershell
# Windows
./scripts/setup.ps1
# or, if script execution is blocked:
powershell -ExecutionPolicy Bypass -File .\scripts\setup.ps1
```

```bash
# Linux / macOS
chmod +x scripts/*.sh
./scripts/setup.sh
```

`setup` checks for `rustc`, `cargo`, Node ≥ 20 and npm, then runs `npm --prefix frontend install`. Flags: `-SkipFrontend` (PowerShell) / `--skip-frontend` (bash). It does not install mpv; it prints the next steps.

## 3. Running the app

### Option A — standalone API + Vite (fastest loop)

```powershell
./scripts/dev.ps1        # sets LAFLIX_DATA_DIR=<repo>/.laflix-dev if unset
```

```bash
./scripts/dev.sh
```

The script starts `cargo run -p laflix-api --bin laflix-server`, waits for `<dataDir>/dev-port` (up to 120 s), then starts `npm --prefix frontend run dev`. Both children are stopped together on exit.

Manual equivalent:

```bash
# Terminal 1
LAFLIX_DATA_DIR="$PWD/.laflix-dev" cargo run -p laflix-api --bin laflix-server

# Terminal 2
npm --prefix frontend run dev
```

Open <http://127.0.0.1:5173>.

### Option B — Tauri desktop shell

```bash
cd apps/desktop
npx @tauri-apps/cli@2 dev
```

- `tauri.conf.json` runs `npm --prefix ../../../frontend run dev` as `beforeDevCommand`, waits on `http://127.0.0.1:5173`, and opens the window (1440×900).
- The Rust core runs inside the Tauri process: the shell binds `127.0.0.1:0`, starts the API on a dedicated runtime thread, and the webview fetches base URL + token through the `api_bootstrap` Tauri command. You do **not** need `laflix-server` or `.laflix-dev` in this mode.
- Use `cargo run` from the repository root only for the API; the desktop binary is built through Cargo in `apps/desktop/src-tauri` (or `cargo build -p laflix-desktop` from the root).
- The first Tauri run compiles the whole Tauri dependency tree and can take several minutes.

### Option C — standalone API only

```bash
cargo run -p laflix-api --bin laflix-server
```

Useful for exercising endpoints with `curl`/scripts. The server prints `LAFLIX backend ready: http://127.0.0.1:<port> (token in dev-token)` and writes `dev-port`/`dev-token` into the data directory.

### Option D — static frontend against a running API

```bash
VITE_LAFLIX_API_URL=http://127.0.0.1:49446 VITE_LAFLIX_TOKEN=<token> npm --prefix frontend run build
npm --prefix frontend run preview    # http://127.0.0.1:4173
```

The API's CORS allowlist includes `http://127.0.0.1:4173` and `http://localhost:4173`. For a token you control, run your own API process and read `<data>/dev-token`.

## 4. Environment variables

| Variable | Used by | Default | Effect |
| --- | --- | --- | --- |
| `LAFLIX_DATA_DIR` | Rust core, `laflix-server`, Vite dev middleware | OS data dir + `LAFLIX` | Data root: `laflix.db`, `downloads/`, `addons/`, `logs/`, `dev-port`, `dev-token`. The Vite middleware reads `dev-port`/`dev-token` from `LAFLIX_DATA_DIR` or `<repo>/.laflix-dev`. |
| `LAFLIX_CACHE_DIR` | Rust core | OS cache dir + `LAFLIX` | Cache root: `subtitles/`, `images/`. |
| `LAFLIX_PORT` | `laflix-server` | `0` (ephemeral) | Fixed loopback port for the standalone server. Invalid → ephemeral. Ignored by the Tauri shell. |
| `LAFLIX_MPV_PATH` | Core at startup | unset | Explicit mpv executable; trimmed/quotes removed; must exist and be executable. Restart required. |
| `LAFLIX_FFMPEG_PATH` | Embedded player at startup | unset | Explicit ffmpeg executable for embedded HLS/transcode playback. Restart required. |
| `LAFLIX_FFPROBE_PATH` | Embedded player at startup | unset | Explicit ffprobe executable (defaults to the sibling of ffmpeg / PATH). |
| `RUST_LOG` | Both binaries (`tracing_subscriber`) | `info,laflix_api=debug` (server) / `info,laflix_api=info` (desktop) | e.g. `RUST_LOG=debug,laflix_torrent=trace`. |
| `VITE_LAFLIX_API_URL` | Frontend build/dev | unset | Base URL of an API for static hosting. Requires `VITE_LAFLIX_TOKEN`. |
| `VITE_LAFLIX_TOKEN` | Frontend build/dev | unset | Bearer token for the above. |

Do not commit `.env` files; `frontend/.env*` and root `.env` are git-ignored via `.env`.

## 5. Dev bootstrap flow (standalone mode)

```
laflix-server                          Vite dev server (port 5173)             Browser
     │                                            │                                  │
     │ AppPaths::resolve()                        │                                  │
     │ AppState::initialize()                     │                                  │
     │ bind 127.0.0.1:<port>                      │                                  │
     │ write <data>/dev-port, dev-token           │                                  │
     │                                            │  GET /__laflix/bootstrap         │
     │                                            │◀─────────────────────────────────┤
     │                                            │ middleware reads both files      │
     │                                            │ returns {baseUrl, token} or 503  │
     │                                            │─────────────────────────────────▶│
     │  GET /api/... Authorization: Bearer token  │                                  │
     │◀───────────────────────────────────────────────────────────────────────────────┤
```

If port/token files are missing or stale, `/__laflix/bootstrap` returns `503` with code `api_not_running`; the UI shows an error state and the browser console shows failed fetches until the API is started and the page reloaded. The frontend caches the bootstrap object in memory and clears it on failure.

In Tauri mode the flow is: `window.__TAURI_INTERNALS__.invoke('api_bootstrap')` → `{ baseUrl, token }` from the managed state.

## 6. Data directories and logs

| Default (Windows / Linux / macOS) | Contents |
| --- | --- |
| `%APPDATA%\LAFLIX` / `~/.local/share/LAFLIX` / `~/Library/Application Support/LAFLIX` | Data root |
| `%LOCALAPPDATA%\LAFLIX` / `~/.cache/LAFLIX` / `~/Library/Caches/LAFLIX` | Cache root |

Inside the data root: `laflix.db` (SQLite), `downloads/` (default torrent download folder), `addons/` (reserved), `logs/` (created, currently unused — logs go to stdout/stderr), and in standalone mode only `dev-port` and `dev-token`.

Logs: `tracing` writes to stdout/stderr. In dev the Vite terminal shows frontend output and the API runs in its own terminal/window (the `dev` scripts prefix output). Browser-side issues are visible in the WebView/browser devtools; in Tauri dev builds use the webview inspector (right-click → Inspect in debug builds where enabled, or launch with the Tauri devtools feature).

Reset local state without deleting files: Settings → Privacy → Reset local data, or `POST /api/privacy/reset` with `{"confirm": true}`. Nuclear option: stop LAFLIX and delete the data directory.

## 7. Common issues

| Symptom | Cause / fix |
| --- | --- |
| UI shows "The local LAFLIX API is not running" / Vite bootstrap 503 | Start the API, or set `LAFLIX_DATA_DIR` so the Vite middleware reads the same directory the API writes to (`scripts/dev.*` does this). |
| `error: linker cc not found` / MSVC link errors on Windows | Install the C++ build tools / a C compiler and restart the terminal. |
| Tauri build fails with missing `webkit2gtk-4.1` or `gdk-3.0` | Install the Linux Tauri prerequisites listed in §1. |
| `cargo check -p laflix-desktop` fails on `frontend/dist` | Build the frontend first (`npm --prefix frontend run build`); `tauri::generate_context!` embeds `dist`. |
| `error while loading shared libraries: libwebkit2gtk-4.1.so` at runtime | Runtime library missing or version mismatch; install the `-dev`/runtime packages matching your distro. |
| Port 5173 already in use | Vite is configured with `strictPort: true`. Stop the other process or change the port in both `vite.config.ts` and `tauri.conf.json` (`devUrl`). |
| `mpv was not found` in logs | Install mpv or set `LAFLIX_MPV_PATH`, then restart. |
| Playback says engine unavailable | Same as above; check `GET /api/bootstrap` → `engine.mpvAvailable`. |
| mpv window not visible / overlay out of sync | mpv opens its own window (`--force-window=yes`); the browser overlay is separate. On multi-monitor setups move the mpv window to the same display. |
| Torrent engine unavailable | Check that the data/download directory is writable; see logs (`failed to start torrent session`). |
| PowerShell: "running scripts is disabled on this system" | Run `powershell -ExecutionPolicy Bypass -File .\scripts\setup.ps1` or `Set-ExecutionPolicy -Scope Process Bypass`. |
| `laflix-server` exits at startup | Read the printed error (cannot create data dirs, database migration failure, port bind failure when `LAFLIX_PORT` is already taken). |
| Frontend type errors after pulling | Run `npm --prefix frontend install` again; `frontend/src/types/api.ts` must match the Rust models. |

## 8. Code layout quick reference

- API routes: `crates/laflix-api/src/routes/*.rs`; router/auth/CORS/limits in `crates/laflix-api/src/lib.rs`.
- Player controller: `crates/laflix-api/src/player.rs`.
- mpv engine: `crates/laflix-player/src/{engine,protocol,discover,types}.rs`.
- Torrent engine & bridge: `crates/laflix-torrent/src/{engine,bridge,hash,media,range}.rs`.
- Add-on protocol: `crates/laflix-addons/src/{client,normalize,manager,stream,store,net}.rs`.
- Providers & resolver: `crates/laflix-providers/src/*.rs`, `crates/laflix-resolver/src/lib.rs`.
- Schema: `migrations/0001_init.sql`.
- Frontend API client and bootstrap: `frontend/src/lib/api.ts`; Vitest config lives in `frontend/vite.config.ts`.
- Tauri shell: `apps/desktop/src-tauri/src/lib.rs`, `tauri.conf.json`.

## 9. Formatting and linting

- Rust: `cargo fmt --all` to format; the workspace builds with default `cargo check/test` warnings. Keep touched files warning-free.
- Frontend: `npm --prefix frontend run typecheck` (strict TypeScript); `npm --prefix frontend run build` runs `tsc --noEmit` then `vite build`.
- JSON/YAML: 2-space indent as configured in `.editorconfig`.
- Line endings: LF for source files (`.gitattributes` enforces it; Windows batch files are CRLF).

## 10. Scripts reference

| Script | Purpose |
| --- | --- |
| `scripts/setup.ps1` / `setup.sh` | Check toolchain, install frontend dependencies. `-SkipFrontend` / `--skip-frontend`. |
| `scripts/dev.ps1` / `dev.sh` | Start API + Vite together; sets `LAFLIX_DATA_DIR=<repo>/.laflix-dev` when unset. |
| `scripts/build.ps1` / `build.sh` | Build frontend, then `cargo build --release -p laflix-desktop`. `-Bundle` / `--bundle` also runs Tauri bundling in `apps/desktop`. |
| `scripts/test.ps1` / `test.sh` | Rust workspace tests (excluding desktop), frontend typecheck and Vitest. |
| `scripts/gen_icon.py` | Regenerates the 1024×1024 source icon for `npx @tauri-apps/cli@2 icon` (Python + Pillow). |

All scripts resolve the repository root from their own location and can be run from any working directory.
