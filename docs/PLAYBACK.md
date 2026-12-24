# Playback: mpv, Player Controller & Torrent Streaming

LAFLIX plays media **inside the app window by default** using HTML5 `<video>` plus an FFmpeg-backed local HLS pipeline (see §0). An **external mpv process** remains available as an optional engine over mpv's JSON IPC protocol. Torrents are downloaded by librqbit and exposed to the player through a localhost-only HTTP range bridge.

Sources: `crates/laflix-player`, `crates/laflix-torrent`, `crates/laflix-api/src/player.rs`, `crates/laflix-core/src/models/player.rs`, `frontend/src/pages/PlayerPage.tsx`.

## 0. Embedded in-window player (default)

The frontend plays media inside the app window with an HTML5 `<video>` element; no mpv window is involved.

- **Mode selection.** `POST /api/webplayer/start` resolves the source (direct URL, HLS/DASH URL, local file path, or `librqbit` bridge URL after magnet metadata). HTTP(S) URLs whose path ends in `.mp4`, `.webm`, `.m4v`, `.mov` or `.ogv` use **direct mode** (`<video src>` natively, no FFmpeg). Everything else uses **HLS mode**: FFprobe enumerates streams/duration and FFmpeg writes an event HLS playlist (`index.m3u8` + `seg_*.ts`, 4 s target segments) into `<cache>/hls/<session>/e<epoch>/`.
- **Codec strategy.** H.264 video and AAC audio are stream-copied; other codecs (HEVC, AV1, VC-1, AC-3, DTS, …) are transcoded with `libx264 -preset veryfast -crf 23` + AAC 160 kbps stereo. Segments are force-aligned every 4 s in transcode mode.
- **Cancelling a start.** While `/api/webplayer/start` is resolving (torrent metadata, FFprobe probe, FFmpeg spawn) the source picker shows a **Cancel** button (the close button/Esc also cancel). The client invalidates the pending request and sends `POST /api/webplayer/command { "action": "cancelStart" }`: the backend cancels the torrent metadata lookup (cleaning up), kills FFprobe (`kill_on_drop`), never publishes a pending session, and returns `409 conflict` to the start request. Backend start work does not hold the webplayer state lock while probing, so cancel/state calls stay responsive. A newer start supersedes an older pending one; `stop` also cancels a pending start.
- **Authenticated HLS.** The playlist/segments are served by `GET /api/webplayer/hls/{sessionId}/e{epoch}/{index.m3u8|seg_NNNNN.ts}` on the loopback API only. hls.js is configured with `xhrSetup` to send the per-run bearer token; file names are strictly validated.
- **Seeking & audio switching.** Seeking outside the current playlist window, and switching audio tracks, kill the FFmpeg child and restart it at the requested position / audio stream in a **new epoch directory** (`start_offset_seconds` tells the frontend the absolute media time of `video.currentTime === 0`). Audio streams are enumerated by FFprobe (index, codec, channels, language, title); the default picks `playback.preferredAudioLanguage`.
- **High-speed playback (up to 50×).** Speeds `0.5×–16×` set the `<video>` element's `playbackRate` directly (16× is Chromium/WebView2's `HTMLMediaElement` ceiling; beyond it throws `NotSupportedError`). Speeds above 16× (presets 25× and 50×) submit `setSpeed` to the backend, which restarts FFmpeg in a new turbo epoch with `-vf setpts=PTS/N,fps=25` and `-af atempo=N`: timestamps are compressed by N, intermediate frames dropped to 25 fps output, audio pitch preserved, H.264/AAC re-encoded, and 2 s segments used so the first playlist entry appears quickly. `streamSpeed` in the session reports N. The player maps source time as `startOffsetSeconds + currentTime × streamSpeed`, so the seek bar, configurable skips (default ±10 s / Shift ±30 s), subtitles, progress saves and history stay in source seconds. Returning to ≤16× restarts a normal 1× epoch at the current position; seeking/audio switches inside turbo keep the factor. Direct MP4/WebM sessions upgrade to the FFmpeg HLS pipeline the first time a speed above 16× is chosen. Turbo reads the source at N× realtime and re-encodes — 50× needs CPU headroom and fast storage/network.
- **Controls.** Seek bar with a live timeline tooltip on hover/drag (target time + percentage), configurable skip step (default ±10 s, Shift ±30 s from Settings → Playback `skipSeconds` / `skipLongSeconds`; applies to arrow keys, the skip buttons and the mpv engine too), play/pause, volume slider + mute, speed (0.5×–16× native, 25×/50× FFmpeg turbo; pitch preserved), audio-track menu, subtitle menu, fullscreen, stats panel, next episode, auto-hiding overlay. Keyboard: `Space`/`K` toggle, `←/→` ±10 s, `↑/↓` volume, `M` mute, `F` fullscreen, `S` stats, `Esc` closes a menu / exits fullscreen / leaves the player.
- **Subtitles.** Opening the subtitle menu queries enabled subtitle add-ons (`GET /api/subtitles/...` with the source's `behaviorHints.videoHash`, `videoSize`, `filename`), converts the chosen track to WebVTT via `POST /api/subtitles/convert`, and overlays the active cue on the video. **Auto subtitle sync:** selecting a track (including automatic preferred-language selection) immediately calls `POST /api/webplayer/sync-subtitle`; the backend extracts up to 240 s around playback as 8 kHz mono PCM with FFmpeg and cross-correlates 50 ms log-RMS audio energy against merged cue activity over offsets −60…+60 s (0.05 s steps). Only a strong, well-separated peak (`confident`: correlation ≥ 0.10, margin ≥ 0.02 over the best peak outside ±2 s, dynamic-range std ≥ 0.25, cue coverage ≤ 85%) is applied automatically; the offset shifts the overlay lookup (`activeCue(cues, currentAbs − subtitleOffset)`). The subtitle menu shows **Subtitle timing**: current offset, Auto-sync button/status (`Auto-sync ready` / `Analysing audio…` / `Auto-matched −1.25s · 82%` / `No confident match` / `Auto-sync unavailable`), manual nudge buttons (−5 s, −0.5 s, +0.5 s, +5 s) and Reset. Unmatched auto-sync leaves 0 offset; manual Auto-sync reports the unmatched state without shifting. The preferred `playback.subtitleLanguage` is auto-selected once per session when a matching track exists.
- **Progress & history.** The page saves `PUT /api/progress` every 5 seconds and on stop/end, and appends one `POST /api/history` entry per session when playback stops, ends, or the player is left by any route. Completed state uses the same `playback.completedThreshold`.
- **Torrents.** Magnet/torrent sources start through `laflix-torrent` exactly like the mpv path (uploads disabled, single-file selection, `torrentMaxDownloadKbps` respected). The HUD shows seeders (from the source candidate), live peers, progress and download speed polled from `GET /api/torrents`; it fades out with the auto-hiding controls and returns when the mouse moves; `stop` stops the torrent and removes partial files when `torrentStopAfterPlayback` is on.
- **FFmpeg discovery.** `LAFLIX_FFMPEG_PATH` / `LAFLIX_FFPROBE_PATH`, `PATH`, `%LOCALAPPDATA%\LAFLIX\ffmpeg\bin` (the Windows installer's destination), `%LOCALAPPDATA%\Programs\ffmpeg\bin`, `%ProgramFiles%\ffmpeg\bin`, `C:\ffmpeg\bin`, and common Unix locations. Both binaries are required; without them only direct MP4/WebM URLs play and the player shows an explicit error pointing to Settings.
- **Windows installer automation.** During installation, `nsis/install-ffmpeg.ps1` downloads FFmpeg essentials from gyan.dev and extracts only `ffmpeg.exe` + `ffprobe.exe` into `%LOCALAPPDATA%\LAFLIX\ffmpeg\bin` when no existing pair is found (PATH, LAFLIX folder, `Programs\ffmpeg\bin`, `C:\ffmpeg\bin`). The finish screen offers an opt-in checkbox (checked on a fresh install, unchecked when an existing LAFLIX database is found) to auto-install Torrentio (`https://torrentio.strem.fun/manifest.json`, site https://torrentio.org) on first launch: the installer writes `%APPDATA%\LAFLIX\install-torrentio.flag`, which `AppState::initialize` consumes and installs asynchronously in the background.
- **Data & sync:** Settings → Storage → Data & sync exports/imports the version-2 backup file (progress, watch history, library, collections, search history, settings, add-ons, providers) for moving between devices without an account.
- **Windows console:** FFmpeg and FFprobe children are spawned with `CREATE_NO_WINDOW`; no console windows appear during probing or playback.
- **Windows console:** FFmpeg/FFprobe children are spawned with `CREATE_NO_WINDOW`; no console windows appear during probing or playback.
- **Not yet wired:** DirectUrl provider `headers` are sealed and forwarded to mpv, but the embedded path does not inject them into FFmpeg/`<video>` yet; `<video>` direct mode only exposes a single default audio track.


## 1. mpv discovery

`discover_mpv()` runs once at backend startup. Order:

1. **`LAFLIX_MPV_PATH`** — trimmed, surrounding double quotes stripped; accepted only if it points to an existing executable *file*.
2. **`PATH`** — each directory is checked for the platform executable name (`mpv.exe` on Windows, `mpv` elsewhere). Empty entries are skipped. `libmpv-2.dll`, `mpv-2.dll` or other libraries are never matched.
3. **Platform common directories** (in order):

| OS | Directories |
| --- | --- |
| Windows | `%ProgramFiles%\mpv`, `%LOCALAPPDATA%\Programs\mpv`, `%LOCALAPPDATA%\Microsoft\WinGet\Links`, `%ProgramData%\chocolatey\bin`, `%USERPROFILE%\scoop\shims`, `C:\tools\mpv` |
| macOS | `/opt/homebrew/bin`, `/usr/local/bin`, `/Applications/mpv.app/Contents/MacOS` |
| Linux / other Unix | `/usr/bin`, `/usr/local/bin`, `/snap/bin`, `/var/lib/flatpak/exports/bin` |

On Unix a candidate must have an execute permission bit. A missing or invalid `LAFLIX_MPV_PATH` falls through to `PATH` and the common directories.

Version probe: `<binary> --version` with a 3 s timeout, stdout capped at 8192 bytes, hidden console on Windows (`CREATE_NO_WINDOW`). The first output line mentioning mpv yields its first two tokens (e.g. `mpv 0.38.0`) as `engineVersion`.

If no mpv is found:

- The backend logs a warning; `GET /api/bootstrap` and `GET /api/player` report `mpvAvailable: false`.
- The resolver marks every `http`/`hls`/`dash`/`local`/`personalMedia` candidate `unavailable` with note `mpv playback engine not found`; torrents additionally name the engine when the torrent engine is also absent.
- `POST /api/play` returns `503 unavailable`: *"mpv playback engine not found. Install mpv or set LAFLIX_MPV_PATH, then restart LAFLIX."*
- The Player page shows an **"mpv playback engine not installed"** screen with install hints (`winget install mpv`, `brew install mpv`, distribution package, or `LAFLIX_MPV_PATH`) and does not pretend playback can start.

Changing `LAFLIX_MPV_PATH` or installing mpv requires restarting LAFLIX. The UI screen recommends mpv 0.37 or newer.

## 2. Spawning mpv

`MpvEngine::spawn(binary)` creates a unique IPC endpoint, spawns mpv with `kill_on_drop(true)`, connects with retry, and performs an IPC handshake before returning.

**Spawn arguments** (`build_spawn_args`):

```
--idle=yes --no-terminal --force-window=yes --keep-open=no
--input-ipc-server=<endpoint> --osd-level=0 --osc=no
--save-position-on-quit=no --resume-playback=no --load-scripts=no
--msg-level=all=warn --user-agent=LAFLIX/0.1 --hwdec=auto-safe
--cursor-autohide=1000 --input-default-bindings=yes
```

The user's mpv config is **not** disabled (`--no-config` is deliberately absent); explicit CLI options win over config. stdin/stdout/stderr are null; on Windows the process is created with `CREATE_NO_WINDOW`.

**IPC endpoint** (`make_endpoint`):

- Windows: named pipe `\\.\pipe\laflix-mpv-<32 hex uuid>`.
- Unix: Unix domain socket `<temp_dir>/laflix-mpv-<32 hex uuid>.sock`, removed on shutdown.

**Connection & handshake:**

- Retry opening the endpoint every 50 ms for up to 5 s; abort early if mpv exits.
- Send `["get_version"]` with a 5 s timeout; then send `observe_property <id> <name>` (id 1..=30) for each observed property with a 5 s timeout each. A property an older mpv rejects is logged and skipped; transport errors abort startup.
- On any failure the child is killed and reaped.

**Observed properties** (ids 1–30, in order):

```
time-pos, duration, pause, volume, mute, speed, fullscreen,
track-list, current-tracks/audio, current-tracks/sub, current-tracks/video,
width, height, demuxer-cache-time, frame-drop-count, video-aspect-override,
eof-reached, idle-active, core-idle, path, media-title, video-format,
audio-codec-name, container-fps, estimated-vf-fps, display-sync-active,
audio-params, video-params, file-size, hwdec-current
```

Property changes update an in-memory `MpvSnapshot` exposed via `PlayerState`. `track-list` entries are normalised into `MediaTrack { id, kind, title, lang, codec, selected, external, default }`.

**Events:** `file-loaded` resets the `ended` flag and emits `MpvEvent::FileLoaded`; `end-file` emits `MpvEvent::Ended { reason }` (with `file_error` recorded and an `Error` event emitted when present). EOF on the IPC stream, spawn/exit detection or an oversized IPC line (over **1 MiB**) emits `MpvEvent::Exited`. Command replies are matched by `request_id`; a reply error string becomes `Upstream("mpv error: …")`.

**Request timeouts:** commands 10 s, `loadfile` 5 s, handshake 5 s.

## 3. Loading a file

`MpvEngine::load(url, opts)` sends, in order:

1. `["loadfile", url, "replace", -1, "<options>"]` where `<options>` is `pause=no` or `start=<seconds>,pause=no` when a resume position is given.
2. `set_property sub-scale <subtitleScale / 100>`
3. `set_property http-header-fields <formatted headers>` (the controller passes the decrypted `headers` of the selected DirectUrl provider; empty for add-on streams)
4. `set_property alang <preferred audio language or "">`
5. `set_property slang <preferred subtitle language or "">`
6. `set_property sid <"auto" if a subtitle language is set, else "no">`
7. For each automatic subtitle file: `["sub-add", <path>, "auto", <title>, <lang>]` — a rejected external subtitle is logged and does not fail the load.

After `loadfile` is accepted, per-file snapshot state is reset immediately (position, duration, tracks, error, etc.); global mpv settings (volume, speed) survive a load. The initial position is updated from `start_seconds`.

## 4. Player controller (API layer)

`PlayerController` in `crates/laflix-api/src/player.rs` owns the active session. One session is active at a time; `play` and `stop` are serialized by an operation mutex and transport commands take the same lock, while state reads take a short-lived inner lock.

### Starting a session (`POST /api/play`)

1. Stop any previous session (persists its progress/history, shuts down mpv, stops torrent).
2. Load settings. Require an mpv binary.
3. `prepare_target` validates the source type:

| `sourceType` | What is handed to mpv |
| --- | --- |
| `http`, `hls`, `dash` | The source URL, validated as http(s). Required. |
| `local`, `personalMedia` | If the URL starts with `http(s)://`, validated as a URL; otherwise it must be an existing file (absolute path or path as given). Missing/non-file → `503 unavailable`. |
| `magnet`, `torrent` | A magnet URI (only when the `url` starts with `magnet:`) and/or `infoHash`. If neither is present → `503 unsupported` (".torrent file URLs are not supported directly; use a magnet link or info hash"). Starts the torrent engine (metadata resolution may take up to 30 s), receives a localhost bridge URL. |
| `external` | `503 unsupported` ("external targets cannot be played inside LAFLIX"). |
| `unknown` | `503 unsupported`. |
| any candidate with compatibility `unavailable` | `503 unavailable` with the resolver's note. |

4. Compute start position: `startPositionSeconds` if finite and ≥ 0, else 0. If `playback.resumeBehavior == "never"`, force 0. The frontend computes the resume position from saved progress; the backend does not look it up itself.
5. Automatic subtitle pickup (see §6).
6. Spawn a fresh `MpvEngine` for the session and `load` the target URL with start position, subtitle scale (`playback.subtitleScale`, clamped 50–300), preferred audio language, preferred subtitle language and auto-picked subtitle files.
7. Create a `PlaybackSessionInfo` (`sessionId` uuid, media fields, provider info, `engine: "mpv"`, resolved `streamUrl` — the bridge URL for torrents, `startedAt`, `resumedFrom` when start > 0, `nextEpisode` when supplied) with status `loading`.
8. Spawn the watcher task and return the state.

If spawn or load fails, mpv is shut down, a torrent started for this request is stopped with cleanup, and the error is returned.

### Watcher, progress and history

The watcher ticks once per second and listens for mpv events:

| Event | Effect |
| --- | --- |
| `FileLoaded` | `loading` → `playing`, or `paused` if mpv reports paused. |
| `Ended { reason }` | `redirect` is ignored. `eof`, `stop`, `quit`, `error` (and other reasons like `redirect` handled above) finalize the session once with `ended = (reason == "eof")`. Status becomes `ended`, or `error` when reason is `error`; `stop`/`quit` leave the session status alone. The watcher exits on `eof`, `error`, `stop`, `quit`. |
| `Error(message)` | Finalizes once with reason `error`, sets status `error` and the error message. |
| `Exited` | Finalizes once with reason `exited`, then sets status `error` with `"mpv exited unexpectedly"` if a session was active. |
| ticker | While `positionSeconds > 0`, every **5 seconds** persists progress (`persist_progress`). |

**Progress finalization** (on end, error, exit or `stop`):

- `completed` = true when the session ended with `eof`, or when `position / duration * 100 >= completedThreshold` (settings, default 92).
- The final progress row is written when position ≥ 1 s or completed. Progress rows with `completed=false` and position < 1 s are skipped during periodic saves.
- A watch-history entry is appended **once per session** when `privacy.saveWatchHistory` is true and position ≥ 1 s. It includes media/episode fields, duration and the completed flag.

**State derivation:** `status` is `ended` when mpv reports EOF while playing/paused; `paused` reflects the controller status or mpv's pause property; volume falls back to 100 and speed to 1.0 when mpv reports zero; `tracks`, `videoWidth/Height`, `droppedFrames`, `cacheSeconds`, `aspectRatio` come from the mpv snapshot.

### Commands (`POST /api/player/command`)

Implemented through mpv properties/commands:

| Action | mpv call |
| --- | --- |
| `play` / `pause` / `togglePause` | `set_property pause` |
| `seek` / `seekBy` | `["seek", target, "absolute"]`, clamped to `[0, duration]` |
| `setVolume` | `set_property volume` (0–100) |
| `setMute` | `set_property mute` |
| `setSpeed` | `set_property speed` (0.25–4.0 only) |
| `setFullscreen` | `set_property fullscreen` |
| `setAudioTrack` | `set_property aid <n | "no" | "auto">` |
| `setSubtitleTrack` | `set_property sid <n | "no" | "auto">` |
| `addSubtitle` | URL validated (http/https, private network allowed), then `["sub-add", url, "select", title, lang]` |
| `setAspectRatio` | `set_property video-aspect-override` (`auto`/`-1` → `-1`, `fill`/`-2` → `-2`, or one of `16:9`, `4:3`, `21:9`, `1.85:1`, `2.39:1`, `1:1`) |
| `stop` | Full stop and teardown (see below) |

Track ids must be numeric (`u32`), `"no"` or `"auto"`.

### Stopping and teardown

`stop` increments the session generation (invalidating the watcher), aborts the watcher task, finalizes progress/history if not already finalized (treating mpv's `ended` flag as EOF), shuts mpv down with a 3 s timeout, and stops the session's torrent if any. `streaming.torrentStopAfterPlayback` (default `true`) decides whether partial files are deleted. Final status is `idle`. The Tauri shell and `laflix-server` call `player.shutdown()` on exit with a 4–5 s timeout.

## 5. Automatic subtitles

Runs inside `play` before mpv is spawned. It is best-effort: any failure yields no automatic subtitle and playback continues.

1. If `playback.subtitleLanguage` is blank, skip. Otherwise `wanted` = lowercased trimmed language.
2. Target id = `episodeId` if present, else `mediaId`.
3. Extras from the source's behaviour hints: `videoHash`, `videoSize`, `filename`.
4. Add-ons are iterated in name order; eligible = enabled, network permission, `subtitles` resource permitted, manifest supports `subtitles` for the type/target (and type allowed when `manifest.types` is non-empty). Each gets a **10 s** timeout.
5. The first track whose language matches wins: language lowercased, primary subtag before `-`/`_`; match when `lang == wanted`, `wanted` starts with `lang`, or `lang` starts with `wanted` (so `en` matches `en`, `eng`, `en-US`).
6. The subtitle file URL is validated with the current URL policy (`allowLocalNetworkAddons` governs private targets), fetched with a 15 s client timeout and a **4 MiB** cap, format-detected, converted to WebVTT and written to `<cacheDir>/subtitles/<sanitized "{targetId}-{trackId}">.vtt`.
7. The file is passed to mpv via `sub-add … auto <title> <lang>`, and `slang` is set to the preferred language.

The manual subtitle list (`GET /api/subtitles/...`) and WebVTT preview endpoint (`POST /api/subtitles/convert`) are separate; converting a subtitle there does not attach it to mpv.

## 6. Torrent engine

Crate: `laflix-torrent`. Dependency: `librqbit 9.1` with `default-features = false`, features `rust-tls` and **`disable-upload`**.

### Session

One `librqbit::Session` per `TorrentEngine`:

- **DHT enabled** (`DhtSessionConfig` defaults for bootstrap/port; persistence disabled).
- **Persistence off**, `fastresume: false` — no `.rqbit` state files.
- **Uploads disabled** three ways: compile-time `disable-upload` feature, `SessionOptions.disable_upload = true`, and `LimitsConfig.upload_bps = None`. Per-start `max_upload_kbps` is ignored. Settings validation forces `torrentMaxUploadKbps = 0`. Status reporting always returns `uploadSpeedBps = 0`.
- **Listen address** `127.0.0.1:0` (loopback, ephemeral). No UPnP/NAT-PMP is configured, no public interface is bound. `torrentListenPort` is accepted in settings but the session listener is fixed at engine creation; per-start values are logged as ignored.
- Local service discovery disabled.
- Download directory: `streaming.torrentDownloadDir` if non-empty, else `<dataDir>/downloads`; created if missing.
- If the engine fails to start, the API logs a warning, runs with `torrent: None`, and the resolver marks magnet/torrent sources unavailable (`torrent engine not available`).

### Starting a stream

1. **Identity** (`hash.rs`): magnet URI takes precedence when non-empty; it must parse and contain a v1 `btih` info hash (v2-only `btmh` magnets are rejected as unsupported). A magnet's scheme prefix is lowercased; otherwise a raw info hash (40 hex or 32 base32 characters) is normalised to 40 lowercase hex and wrapped in `magnet:?xt=urn:btih:<hash>`. Missing/invalid → `invalid_input`. The engine key `id` is the 40-hex v1 info hash. Restarting the same hash stops the previous entry keeping files on disk.
2. **Metadata-only pass**: `add_torrent(magnet, list_only: true)` with a **30 s** timeout. Validates the returned info hash matches the request. Builds the file list with `is_media` flags from the extension list (`mp4, mkv, webm, avi, mov, m4v, ts, m2ts, flv, wmv, mpg, mpeg, ogv, 3gp`).
3. **File selection** (`select_file_index`): explicit `file_index` if given and in range; otherwise the **largest video file** (ties go to the earliest index). No video file → `unsupported`.
4. **Add for download**: reuses the resolved torrent bytes (no second metadata fetch) with `only_files: [selectedIndex]`, `overwrite: true`, `paused: false`, and `LimitsConfig { download_bps: maxDownloadKbps × 1024 or None, upload_bps: None }`.
   - *Sequential streaming:* librqbit 9.1 has no `sequential` flag. Ordering comes from downloading only the selected file and from open `FileStream`s, which prioritise the next pieces sequentially (32 MiB lookahead); file priority covers the prefix before a stream opens.
5. **Bridge registration**: generates a 32-hex random capability token (`uuid::Uuid::new_v4().simple()`) and stream URL `http://127.0.0.1:<bridgePort>/stream/<infoHash>/<token>`, stores the entry, returns `TorrentStatus` with `streamUrl`. The call returns once the URL is registered — it does **not** wait for the download to finish or even for the first piece.

`TorrentStatus` fields: `id`, `infoHash`, `name`, `state` (`fetchingMetadata | downloading | completed | stopped | error`), `files[]` (`index, name, length, isMedia, selected`), `selectedFile`, `totalBytes` (selected file size), `downloadedBytes`, `progress` (selected file), `downloadSpeedBps`, `uploadSpeedBps` (always 0), `peers`, `streamUrl`, `error`. `GET /api/torrents` lists all registered entries sorted by id.

### Localhost range bridge

A second Axum server bound to `127.0.0.1:0` (ephemeral), independent of the main API port and auth.

- Routes: `GET`/`HEAD /stream/{id}/{token}`; other methods → `405`.
- Unknown `id` or wrong `token` → `404` (token compared in constant time, per-torrent).
- `Range` header: single byte range only — `bytes=a-b`, `bytes=a-`, `bytes=-suffix`. Multiple `Range` headers, multi-range values, other units, malformed syntax, `bytes=-0`, or any range on an empty file → `416` with `Content-Range: bytes */<total>`.
- No `Range`: `200` with full representation (`Content-Length: 0` for an empty file). Valid range: `206` with `Content-Range: bytes start-end/total`, clamped to file length.
- Always sends `Accept-Ranges: bytes`, `Content-Length`, `Content-Type` from extension (mp4/m4v → `video/mp4`, mkv → `video/x-matroska`, webm, avi, mov, ts/m2ts → `video/mp2t`, flv, wmv, mpg/mpeg, ogv, 3gp, else `application/octet-stream`).
- Bodies are streamed from librqbit's `FileStream` through a 64 KiB `ReaderStream`; seeking to the range start is supported, and bytes are served **while the file is still downloading** (the stream waits for pieces). If the stream cannot be opened → `503`.
- Dropping the response body (client disconnect) drops the file stream and releases piece priorities.

### Download cap and cleanup

- `set_download_limit(kbps)` updates the session-wide limiter live (applies to active and future torrents); `None` or `0` clears it. Per-torrent caps from `torrentMaxDownloadKbps` are applied at start. `PUT /api/settings` calls this immediately. Valid values are 64..=10,000,000 KiB/s.
- `stop(id, cleanup)` removes the entry and deletes the torrent from the session. Files are only deleted when `cleanup` is true **and** the torrent's output folder is inside the engine's configured download directory; otherwise a warning is logged and files are kept.
- `stop_all(cleanup)` attempts every entry. Drop of the engine cancels the session token and aborts the bridge task.
- On playback stop, cleanup follows `streaming.torrentStopAfterPlayback` (default true). On application exit, all torrents are stopped with cleanup.

## 7. Known limitations

- `.torrent` file URLs are not fetched or parsed. A stream that carries both a `.torrent` URL and an `infoHash` plays via the info hash; one with only a `.torrent` URL fails with `unsupported`.
- Direct URL provider HTTP headers are sealed in SQLite (`valueSealed`), decrypted by the local API, and forwarded to mpv as `http-header-fields` when the selected source belongs to that provider (the embedded player does not apply custom provider headers yet). Header values are never embedded in `StreamCandidate`. Add-on stream `behaviorHints.bingeGroup` is stored but not used by the engine.
- `torrentListenPort` is stored and validated but the engine listener is fixed at startup on an ephemeral loopback port; the per-start port is ignored (logged at debug level).
- mpv is discovered once at startup; installing/moving mpv requires a restart.
- The player drives an external mpv window (`--force-window=yes`); the LAFLIX UI is a full-screen controls overlay that polls `GET /api/player` and sends commands. There is no embedded libmpv video surface, so the mpv window sits above the webview/overlay.
- Verified live with mpv 0.42: an HLS URL from a DirectUrl provider (pause/resume, seek, volume, speed, mute, aspect override, resume from saved position, progress + history persistence), automatic subtitle pickup (OpenSubtitles v3 SRT downloaded, converted to WebVTT and attached as a selected external track), and torrent playback from a public-domain swarm (magnet metadata, single-file sequential streaming through the localhost range bridge, 0 B/s upload, clean stop and partial-file cleanup).

## 8. Troubleshooting

| Symptom | Likely cause and fix |
| --- | --- |
| Player page shows "mpv playback engine not installed" | mpv is not on `PATH` or in a common directory. Install mpv, or set `LAFLIX_MPV_PATH` to the full executable path, then restart LAFLIX. Confirm `GET /api/bootstrap` → `engine.mpvAvailable: true`. |
| `mpv was not found` warning in logs | Same as above; logged at startup. |
| "mpv IPC handshake failed" / "timed out connecting to mpv IPC endpoint" | mpv started but did not open the named pipe/socket within 5 s, or an old/odd mpv build lacks `get_version`. Try a current mpv 0.37+. Check that another security tool is not blocking named pipes or Unix sockets in the temp directory. |
| Video plays but subtitles are missing | Automatic pickup requires `playback.subtitleLanguage` to be set and a subtitle add-on installed (e.g. OpenSubtitles v3). The add-on must permit `subtitles`. Subject-language matching uses the primary subtag (`en` matches `en`, `eng`, `en-US`). |
| Torrent never starts | Metadata lookup can take up to 30 s and needs DHT/peer connectivity. `torrent engine not available` means the engine failed to start (check the data directory is writable). v2-only magnets (`btmh`) are unsupported. |
| Torrent plays then stalls | No uploads are made, so some private trackers/swarms may throttle or refuse; piece availability depends on peers. Check `GET /api/torrents` for progress and speed; lower `torrentMaxDownloadKbps` if needed. |
| Range bridge returns 416 | The player requested a multi-range or unsatisfiable byte range. mpv normally issues valid single ranges; corrupt media or a proxy rewriting `Range` can cause this. |
| Playback starts from 0 instead of resuming | `playback.resumeBehavior` is `never`, no saved progress ≥ 30 s exists, or the client did not pass `startPositionSeconds`. |
| Progress/history not saved | `privacy.saveWatchHistory` affects history only; progress saves at ≥ 1 s played. Watch history requires the same and a clean finalize/stop. |
| Add-on streams appear but are marked unavailable | Resolver compatibility: mpv missing, torrent engine missing, local file gone, or the candidate is External. The note on each candidate states the reason. |
