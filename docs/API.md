# LAFLIX HTTP API

The LAFLIX backend exposes a local JSON API over HTTP/1.1 on `127.0.0.1` only. In the Tauri desktop shell it is served inside the desktop process on an ephemeral port; the standalone `laflix-server` binary serves the same router (default ephemeral port, or `LAFLIX_PORT`).

- **Base URL**: `http://127.0.0.1:<port>`
- **Content type**: `application/json` for responses (except the torrent range bridge, which streams media bytes). Request bodies for `POST`/`PUT`/`PATCH` are JSON.
- **Field naming**: `camelCase`, matching `crates/laflix-core/src/models/*.rs`. The `type` field on media-related objects is literally `"type"`.
- **CORS origins**: `http://127.0.0.1:5173`, `http://localhost:5173`, `http://127.0.0.1:4173`, `http://localhost:4173`, `tauri://localhost`, `http://tauri.localhost`, `https://tauri.localhost`. Allowed headers: `Authorization`, `Content-Type`, `Accept`. Methods: `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `OPTIONS`.
- **Request body limit**: 8 MiB for all routes (`RequestBodyLimitLayer`).
- **Frontend client timeouts**: 30 s default; 45–90 s for search/streams/play/registry calls. The server does not impose an overall request timeout for most routes; slow metadata work is bounded by per-add-on timeouts (settings `streaming.addonTimeoutSeconds`, clamped 5–120 s for the add-on client and 5–60 s inside the metadata engine).

## Authentication

Every `/api/*` route requires a bearer token **except `GET /api/health`**:

```
Authorization: Bearer <token>
```

The token is 32 random bytes hex-encoded (64 lowercase hex characters), generated fresh per process run with `ring::SystemRandom` and compared in constant time.

| Launch mode | How a client learns the base URL + token |
| --- | --- |
| Tauri desktop | The webview calls the Tauri command `api_bootstrap` (via `window.__TAURI_INTERNALS__.invoke`), which returns `{ "baseUrl": "http://127.0.0.1:<port>", "token": "<64 hex>" }`. |
| Standalone `laflix-server` + Vite | The server writes `<dataDir>/dev-port` and `<dataDir>/dev-token`; Vite's dev middleware exposes them at `GET /__laflix/bootstrap`. |
| Static hosting | Build the frontend with `VITE_LAFLIX_API_URL` and `VITE_LAFLIX_TOKEN`. |
| Android shell (scaffold) | `window.LaflixAndroid.getBootstrap()` returns the JSON string. |

Missing or invalid token response:

```http
HTTP/1.1 401 Unauthorized
Content-Type: application/json

{
  "error": {
    "code": "unauthorized",
    "message": "A valid bearer token is required. The token is issued per run by the LAFLIX backend.",
    "status": 401
  }
}
```

## Error format

All handler errors use one envelope:

```json
{ "error": { "code": "not_found", "message": "not found: collection col_x", "status": 404 } }
```

`code` comes from `LaflixError::code()`, `status` from `LaflixError::status()`:

| Variant | `code` | HTTP status |
| --- | --- | --- |
| `NotFound` | `not_found` | 404 |
| `InvalidInput` | `invalid_input` | 400 |
| `Validation` | `validation_failed` | 400 |
| `BlockedUrl` | `blocked_url` | 403 |
| `PermissionDenied` | `permission_denied` | 403 |
| `Unauthorized` | `unauthorized` | 403 (auth middleware returns 401) |
| `Unavailable` | `unavailable` | 503 |
| `Unsupported` | `unsupported` | 503 |
| `Conflict` | `conflict` | 409 |
| `Timeout` | `timeout` | 504 |
| `Network` | `network_error` | 500 |
| `Upstream` | `upstream_error` | 500 |
| `Database` | `database_error` | 500 |
| `Io` | `io_error` | 500 |
| `Other` | `error` | 500 |

Malformed JSON bodies or query parameters are rejected by Axum's extractors (HTTP 4xx) before the handler runs.

## System

| Method | Path | Auth | Description |
| --- | --- | --- | --- |
| GET | `/api/health` | none | Liveness probe. → `{ "status": "ok", "name": "LAFLIX", "version": "0.1.0" }` |
| GET | `/api/bootstrap` | yes | Startup status, engine availability and filesystem paths. |

`GET /api/bootstrap` → `BootstrapResponse`:

```json
{
  "appName": "LAFLIX",
  "version": "0.5.0",
  "apiVersion": "1",
  "status": {
    "addonsInstalled": 3,
    "addonsEnabled": 2,
    "catalogCapableAddons": 1,
    "streamCapableAddons": 0,
    "mpvAvailable": true,
    "mpvPath": "C:\\Program Files\\mpv\\mpv.exe",
    "torrentEngineAvailable": true,
    "defaultDownloadDir": "…\\LAFLIX\\downloads"
  },
  "engine": {
    "mpvAvailable": true,
    "mpvPath": "C:\\Program Files\\mpv\\mpv.exe",
    "mpvVersion": "mpv 0.38.0",
    "torrentAvailable": true,
    "uploadEnabled": false,
    "ffmpegAvailable": true,
    "ffmpegPath": "C:\\ffmpeg\\bin\\ffmpeg.exe",
    "ffmpegVersion": "ffmpeg version …"
  },
  "paths": { "dataDir": "…", "cacheDir": "…", "downloadDir": "…" },
  "startedAt": "2026-12-22T12:00:00Z"
}
```

`uploadEnabled` is always `false`. `engine.ffmpegAvailable/ffmpegPath/ffmpegVersion` report the FFmpeg tools used by the default embedded player.

## Home

| Method | Path | Description |
| --- | --- | --- |
| GET | `/api/home` | Assemble hero + rows from `HomeConfig`, catalog pages, watchlist, progress and history. |
| GET | `/api/home/config` | Read the stored `HomeConfig`. |
| PUT | `/api/home/config` | Replace `HomeConfig`. Body: `HomeConfig`. |

`HomeConfig`:

```json
{
  "hero": [{ "addonId": "com.linvo.cinemeta", "type": "movie", "id": "top" }],
  "rows": [
    { "key": "continue", "title": "Continue Watching", "layout": "continue",
      "source": { "kind": "continueWatching" }, "enabled": true },
    { "key": "trending", "title": "Trending Now", "layout": "wide",
      "source": { "kind": "catalog", "type": "movie", "id": "top" }, "enabled": true },
    { "key": "science-fiction", "title": "Science Fiction", "layout": "poster",
      "source": { "kind": "genre", "type": "movie", "catalogId": "top", "genre": "Sci-Fi" }, "enabled": true },
    { "key": "watchlist", "title": "Your Watchlist", "layout": "poster",
      "source": { "kind": "watchlist" }, "enabled": true },
    { "key": "recent", "title": "Recently Watched", "layout": "poster",
      "source": { "kind": "recentlyWatched" }, "enabled": true }
  ]
}
```

- `addonId` is optional on catalog/genre sources; omitted means "the first enabled add-on exposing this catalog".
- `layout` must be `poster`, `wide` or `continue`.
- `PUT` validation: at most **40 rows** and **12 hero catalogs**; every row needs a non-empty `key` and `title`; unknown layout → 400 `validation_failed`.

`HomeResponse`:

```json
{
  "hero": [ /* MediaSummary[] (up to 6, prefers items with backdrop art) */ ],
  "sections": [
    { "id": "trending", "title": "Trending Now", "layout": "wide", "items": [ /* MediaSummary[] */ ],
      "catalog": { "addonId": "…", "type": "movie", "id": "top", "name": "Top", "genre": null }, "total": null }
  ],
  "status": { /* SystemStatus */ },
  "warnings": ["Hero catalog movie/top: …"]
}
```

Row/catalog failures are reported in `warnings`; the page still renders. Continue-watching rows list up to 20 items; catalog/genre rows return the first page as-is; the hero uses up to 4 candidates per hero catalog.

## Catalogs & meta

| Method | Path | Query | Response |
| --- | --- | --- | --- |
| GET | `/api/catalogs` | `type` (optional) | `CatalogDef[]` from enabled, non-unreachable add-ons with `catalog` permission. |
| GET | `/api/catalog/{media_type}/{catalog_id}` | `addonId`, `skip` (0–100000), any other non-empty parameters become catalog `extra` pairs | `CatalogPage` |
| GET | `/api/discover` | `type` (required), `catalogId` (default `top`), `addonId`, `skip`, `genres` (comma-separated), `year`, `minRating` | `CatalogPage` |
| GET | `/api/meta/{media_type}/{id}` | — | `MetaDetail` |

`CatalogDef`:

```json
{ "addonId": "com.linvo.cinemeta", "addonName": "Cinemeta", "type": "movie", "id": "top",
  "name": "Top", "extraSupported": ["search", "genre", "skip"], "genres": ["Action", "Drama"] }
```

`CatalogPage`:

```json
{ "addonId": "…", "catalogId": "top", "mediaType": "movie", "name": "Top",
  "items": [ /* MediaSummary[] with watchlist/favorite/watched/progress enrichment */ ],
  "hasMore": true, "skip": 0 }
```

- `catalog/{type}/{id}` resolves `addonId` if given; otherwise picks the first enabled operational add-on declaring the catalog. Unknown catalog → 404. Catalog `extra` rules (supported/required parameters) are enforced by the add-on client; `skip` is appended when the catalog supports it.
- `discover` applies `genre` (first non-empty entry) as an add-on extra when the catalog supports it, and forwards `year` as the `genre` extra for year-shaped catalogs (catalog id `year` or genre options that are all 4-digit years). Genre/year/min-rating filters are then applied locally to the returned page. `type=anime` is mapped to `series` and an `Animation` genre is added if not already present. The `query` parameter is accepted for client compatibility and currently ignored.
- `meta` returns cached detail when present; otherwise queries all eligible meta add-ons concurrently, merges missing fields from secondary add-ons into the first success, records the contributing add-on ids in `sources`, and returns 404/500-class errors when no add-on knows the id. `MediaSummary` fields in the response are enriched with local flags.
- `GET /api/meta` is not used for stream resolution; `GET /api/streams` performs its own optional metadata lookup.

`MediaSummary` core fields: `id`, `type` (`movie|series|anime|channel|tv|other`), `name`, `poster`, `background`, `logo`, `year`, `releaseInfo`, `imdbRating`, `genres`, `description`, `runtime`, `addonId`, `catalogId`, `inWatchlist`, `isFavorite`, `watched`, `progress` (`{ positionSeconds, durationSeconds, percentage, episodeId, season, episode, updatedAt } | null`).

`MetaDetail` extends it with `cast`, `director`, `writer`, `country`, `awards`, `website`, `videos` (`{ id, title, season, episode, released, overview, thumbnail, rating }`), `similar`, `trailerYoutubeIds`, `sources`.

## Search

| Method | Path | Query | Response |
| --- | --- | --- | --- |
| GET | `/api/search` | `q` (required), `types` (comma list: `movie`, `series`, `anime`, `channel`, `tv`, `other`; empty → movie + series), `genres`, `year`, `minRating` | `SearchResponse` |
| GET | `/api/search/suggestions` | `q` | `{ "suggestions": string[] }` |
| GET | `/api/search/history` | — | `SearchHistoryEntry[]` (latest 50) |
| DELETE | `/api/search/history` | — | `{ "cleared": number }` |
| DELETE | `/api/search/history/{query}` | — | `{ "removed": boolean }` |

- Empty `q` returns an empty `SearchResponse`; `q` longer than 200 characters → 400 `validation_failed`.
- One query is sent per add-on per requested type to the add-on's first search-capable catalog (preferring id `top`), up to 8 concurrent add-ons. `anime` queries series catalogs and adds `genre=Animation` when supported; results are filtered to Animation.
- `SearchResponse`: `{ query, results: MediaSummary[], sections: CatalogSection[], suggestions: string[], total, warnings: string[] }`. `sections` carry per-catalog result groups (`id = "{addonId}:{type}:{catalogId}"`, title `"{catalog name} · {addon name}"`); `results` is the merged, deduplicated list.
- Successful searches are stored in search history when `privacy.saveSearchHistory` is true.
- Suggestions combine matching past queries (up to 6) with catalog genre completions that start with the query (up to 4 more, total cap 8).

## Streams & subtitles

### GET `/api/streams/{media_type}/{id}`

Query parameters:

| Name | Type | Meaning |
| --- | --- | --- |
| `season` | u32 | Season number for episodic titles. |
| `episode` | u32 | Episode number for episodic titles. |
| `episodeId` | string | Explicit Stremio video id (e.g. `tt0944947:1:2`). Takes precedence over season/episode for the lookup id. |
| `title` | string | Fallback title when metadata cannot be resolved. |
| `year` | string | Fallback year for providers when metadata cannot be resolved. |

Behaviour:

1. Optional metadata lookup (`meta(media_type, id)`); failure is tolerated and the request fields are used instead.
2. Target id = `episodeId` if supplied; else `{id}:{season}:{episode}` for episodic types; else `{id}`.
3. `ProviderRequest { media_type, media_id: targetId, title, year, season, episode, imdb_id: id }`.
4. Queries the provider registry (one add-on streams provider + enabled user providers) and runs the resolver.

Response `StreamsResponse`:

```json
{
  "media": { /* enriched MediaSummary */ },
  "episode": { /* Video | null */ },
  "sources": [ /* StreamCandidate[] sorted by score desc, id asc */ ],
  "providersQueried": ["Add-on streams", "My Direct URLs"],
  "warnings": ["Provider Name: error"]
}
```

Provider failures never fail the request; they appear in `warnings`. See [`PROVIDERS.md`](PROVIDERS.md) for candidate fields, compatibility and scoring.

### GET `/api/subtitles/{media_type}/{id}`

Query: `season`, `episode`, `episodeId`, `videoHash`, `videoSize`, `filename`.

- Target id is computed as in streams. `videoHash`, `videoSize` and `filename` become `videoHash`, `videoSize`, `filename` extras.
- Fan-out to every enabled add-on with network permission, `subtitles` resource permission and manifest support for the type/id. Per-add-on timeout: **15 s**.
- Returns `SubtitleTrackDto[]`:

```json
{ "id": "org.example.subs:abc123", "addonId": "org.example.subs", "addonName": "Subtitles",
  "url": "https://…/sub.srt", "lang": "en", "label": "English", "format": "srt" }
```

`id` is `"{addonId}:{trackId}"`; `format` is inferred from the URL extension when the add-on does not provide one (empty string if unknown).

### POST `/api/subtitles/convert`

Body: `{ "url": "https://…/sub.srt", "format": "srt" | "vtt" | "ass" | "ssa" | null }`.

- URL is validated with the current URL policy (`allowLocalNetworkAddons` permits private/loopback targets; otherwise SSRF-blocked with 403 `blocked_url`), fetched with a 20 s client timeout and an **8 MiB** response cap.
- Format is taken from `format` if given, otherwise detected from URL/content.
- Response: `{ "vtt": "WEBVTT\n\n…", "cues": 123 }`. Parse errors → 400 `validation_failed`.

## Player

| Method | Path | Body | Response |
| --- | --- | --- | --- |
| GET | `/api/player` | — | `PlayerState` |
| POST | `/api/play` | `PlayRequest` | `PlayerState` |
| POST | `/api/player/command` | `PlayerCommand` | `PlayerState` |
| GET | `/api/torrents` | — | `TorrentStatus[]` |

`PlayRequest`:

```json
{
  "source": { /* StreamCandidate exactly as received from /api/streams */ },
  "mediaId": "tt0816692",
  "type": "movie",
  "title": "Interstellar",
  "poster": "https://…",
  "background": "https://…",
  "episodeId": null,
  "season": null,
  "episode": null,
  "episodeTitle": null,
  "startPositionSeconds": 412.5,
  "nextEpisode": { "videoId": "tt0944947:1:2", "season": 1, "episode": 2, "title": "…" }
}
```

- Stops any active session first. Fails with 503 `unavailable` when mpv is missing, the torrent engine is unavailable for a magnet/torrent source, or the source compatibility is `unavailable`; 503 `unsupported` for `.torrent` URLs, External and Unknown sources.
- `startPositionSeconds` is ignored when `playback.resumeBehavior == "never"` or the value is negative/non-finite.
- Response is the new `PlayerState` (status `loading` until mpv reports `file-loaded`).

`PlayerCommand` (internally tagged by `action`):

| Action | Extra fields | Notes |
| --- | --- | --- |
| `play` | — | `pause=false`, status `playing` |
| `pause` | — | `pause=true`, status `paused` |
| `togglePause` | — | flips current paused state |
| `seek` | `positionSeconds` | finite, clamped to `[0, duration]` |
| `seekBy` | `deltaSeconds` | finite, relative to current position, clamped |
| `setVolume` | `volume` | clamped `[0, 100]` |
| `setMute` | `muted` | boolean |
| `setSpeed` | `speed` | must be within `[0.25, 4.0]` |
| `setFullscreen` | `fullscreen` | boolean |
| `setAudioTrack` | `id` | numeric track id, `"no"` or `"auto"` |
| `setSubtitleTrack` | `id` | numeric track id, `"no"` or `"auto"` |
| `addSubtitle` | `url`, `lang?`, `title?` | URL must be http(s); adds via mpv `sub-add … select` |
| `setAspectRatio` | `ratio` | `"auto"`, `"fill"`, `"16:9"`, `"4:3"`, `"21:9"`, `"1.85:1"`, `"2.39:1"`, `"1:1"` |
| `stop` | — | Stops the session, persists progress/history, returns `PlayerState` with status `idle` |

Commands other than `stop` require an active session, otherwise 503 `unavailable` with `"no active playback session"`.

`PlayerState` fields: `engineAvailable`, `engineName` (`"mpv"`), `enginePath`, `engineVersion`, `status` (`idle|loading|playing|paused|ended|error`), `session` (`PlaybackSessionInfo | null`: `sessionId`, `mediaId`, `mediaType`, `title`, `poster`, `background`, `episodeId`, `season`, `episode`, `episodeTitle`, `providerId`, `providerName`, `sourceType`, `sourceTitle`, `quality`, `behaviorHints`, `engine`, `streamUrl`, `startedAt`, `resumedFrom`, `nextEpisode`), `paused`, `positionSeconds`, `durationSeconds`, `volume`, `muted`, `speed`, `fullscreen`, `videoWidth`, `videoHeight`, `droppedFrames`, `cacheSeconds`, `tracks` (`{ id, kind: video|audio|subtitle, title, lang, codec, selected, external, default }[]`), `aspectRatio`, `error`, `updatedAt`.

## Embedded player (`/api/webplayer/*`)

Used by the default in-window player (HTML5 `<video>` + hls.js). Auth is required for every route including HLS files.

| Method | Path | Body / Query | Response |
| --- | --- | --- | --- |
| POST | `/api/webplayer/start` | `PlayRequest` (same shape as `/api/play`) | `WebPlayerSession` (mode `direct` or `hls`, status `preparing`/`ready`) |
| GET | `/api/webplayer/state` | — | `WebPlayerSession` or `null` |
| POST | `/api/webplayer/command` | `WebPlayerCommand` | `WebPlayerSession` for `seek`/`setAudio`/`setSpeed`, `null` for `stop`/`cancelStart` |
| POST | `/api/webplayer/sync-subtitle` | `{ cues: [{ start, end }], positionSeconds? }` | `{ offsetSeconds, confidence, margin, confident, analyzedSeconds, windowStartSeconds }` |
| GET | `/api/webplayer/hls/{sessionId}/e{epoch}/{file}` | `index.m3u8` or `seg_NNNNN.ts` | HLS playlist (`application/vnd.apple.mpegurl`, `no-store`) or MPEG-TS segment (`video/mp2t`) |
| POST | `/api/history` | `HistoryAddRequest` | `{ "added": true, "id": number }` (appends a watch-history row; used by the embedded player) |

`WebPlayerCommand` (internally tagged by `action`):

```json
{ "action": "seek", "positionSeconds": 1234.5 }
{ "action": "setAudio", "index": 2, "positionSeconds": 640.0 }
{ "action": "setSpeed", "speed": 50.0, "positionSeconds": 640.0 }
{ "action": "cancelStart" }
{ "action": "stop" }
```

`WebPlayerSession` fields: `sessionId`, `mode` (`direct` | `hls`), `status` (`preparing` | `ready` | `error`), `streamUrl` (remote URL in direct mode or `/api/webplayer/hls/<sid>/e<epoch>/index.m3u8`), `startOffsetSeconds` (absolute media time of `video.currentTime = 0`), `durationSeconds`, `audioTracks[]` (`index`, `title`, `language`, `codec`, `channels`, `selected`), media fields (`mediaId`, `mediaType`, `title`, `poster`, `background`, `episodeId`, `season`, `episode`, `episodeTitle`), provider fields (`providerId`, `providerName`, `sourceType`, `sourceTitle`, `quality`, `seeders`), `behaviorHints`, `nextEpisode`, `resumedFrom`, `error`, `startedAt`, `epoch`, `ffmpegUsed`, `streamSpeed` (timeline multiplier baked into the stream; `1` normally, e.g. `50` for a 50× FFmpeg turbo epoch), `torrentId`.

- Direct mode is chosen for HTTP(S) `.mp4/.webm/.m4v/.mov/.ogv` URLs; no FFmpeg is involved and `audioTracks` contains one default track.
- HLS mode requires FFmpeg + FFprobe (503 `unavailable` otherwise) and clears any previous session, torrent and HLS cache directory on `start`/`stop`.
- `seek`/`setAudio` restart FFmpeg in a new `epoch` directory; the client reattaches the new `streamUrl` and maps `startOffsetSeconds` onto the absolute timeline.
- `setSpeed` accepts `0.5..=50` (400 `invalid_input` otherwise). Speeds `<= 16` are applied natively by the client (`HTMLMediaElement.playbackRate`); if the current epoch is a turbo stream, the backend restarts a normal 1× stream at `positionSeconds` in a new epoch. Speeds `> 16` (25×, 50×) restart FFmpeg at `positionSeconds` with a time-compressed stream (`streamSpeed = speed`, `setpts`/`fps` + `atempo`, 2 s segments, H.264/AAC). Seeking/audio switches keep the current `streamSpeed`. A `direct` session upgrades to `hls` on its first turbo speed (requires FFmpeg; `503 unavailable` otherwise).
- In a turbo epoch the media element's `currentTime` runs on the compressed timeline; source time is `startOffsetSeconds + currentTime * streamSpeed`.
- `POST /api/webplayer/sync-subtitle` automatically aligns subtitle cues to the active session's audio. The backend extracts up to 240 s around `positionSeconds` (30 s lead, clamped inside the media) as 8 kHz mono PCM with FFmpeg, computes 50 ms log-RMS frames, merges the cue intervals and cross-correlates cue activity against audio energy for offsets from −60 s to +60 s in 0.05 s steps. `confident` is true only when the best correlation is ≥ 0.10 and leads the best far-away peak (outside ±2 s) by ≥ 0.02 — and when the audio has real dynamic range (log-RMS std ≥ 0.25) and cues don't cover > 85% of the window. Apply `offsetSeconds` to every cue time (positive = subtitles later) only when `confident`; max 5,000 cues; empty cues → 400; no FFmpeg / no active session / unknown duration → 503. The player also keeps manual timing controls (−5 s / −0.5 s / +0.5 s / +5 s / Reset) in the subtitle menu.
- `cancelStart` aborts an in-flight `POST /api/webplayer/start` (torrent metadata fetch, FFprobe probe, FFmpeg spawn) and returns `null`; the cancelled start responds `409 conflict` (`"playback start cancelled"`). Safe no-op when nothing is starting. `stop` also cancels a pending start. A newer `start` supersedes an older pending one.
- HLS file names are validated (`index.m3u8` or `seg_<digits>.ts`); requests for inactive sessions or missing segments return 404.


## Library, progress, history & collections

### Library

| Method | Path | Query / body | Response |
| --- | --- | --- | --- |
| GET | `/api/library` | `tab` = `watchlist` (default) · `favorites` · `watching` · `completed` · `recentlyWatched` · `collections`; `sort` = `title` · `year` · `rating`; `q` (title filter) | `{ "items": MediaSummary[], "total": number }` |
| POST | `/api/library/watched` | `MediaRefRequest` | `{ "watched": true }` — upserts progress as completed |
| POST | `/api/watchlist` | `MediaRefRequest` | `{ "added": true }` |
| DELETE | `/api/watchlist/{media_type}/{id}` | — | `{ "removed": boolean }` |
| POST | `/api/favorites` | `MediaRefRequest` | `{ "added": true }` |
| DELETE | `/api/favorites/{media_type}/{id}` | — | `{ "removed": boolean }` |

`MediaRefRequest`: `{ "mediaId": string, "type": string, "name"?, "poster"?, "year"?, "addonId"? }`. `mediaId` must be 1–200 chars; `type` 1–32 chars of `[A-Za-z0-9_-]`; `name` ≤ 300 chars. Unknown `tab` → 400 `invalid_input`. The `collections` tab returns an empty list here; collections are served by `/api/collections`.

### Progress

| Method | Path | Body | Response |
| --- | --- | --- | --- |
| GET | `/api/progress` | — | Continue-watching list: `PlaybackProgress[]` (up to 50; incomplete rows with position ≥ 30 s and, when known, under 97 % of duration) |
| PUT | `/api/progress` | `ProgressUpdateRequest` | `PlaybackProgress` |
| GET | `/api/progress/{media_type}/{id}` | — | `{ "progress": PlaybackProgress \| null }` |
| DELETE | `/api/progress/{media_type}/{id}` | — | `{ "removed": boolean }` |

`ProgressUpdateRequest`: `mediaId`, `type`, `title?`, `poster?`, `year?`, `addonId?`, `episodeId?`, `season?`, `episode?`, `episodeTitle?`, `positionSeconds` (finite ≥ 0), `durationSeconds` (finite ≥ 0), `completed?`. If `completed` is omitted and `durationSeconds > 0`, it is computed as `position / duration * 100 >= playback.completedThreshold`.

`PlaybackProgress` adds `updatedAt` and `completed` to the stored fields.

### History

| Method | Path | Body / Query | Response |
| --- | --- | --- | --- |
| POST | `/api/history` | Body: `{ mediaId, type, title, poster?, episodeId?, season?, episode?, episodeTitle?, durationSeconds?, completed? }` | `{ "added": true, "id": number }` |
| GET | `/api/history` |
| DELETE | `/api/history` | — | `{ "cleared": number }` |
| DELETE | `/api/history/{id}` | — | `{ "removed": boolean }` |

`WatchHistoryEntry`: `id`, `mediaId`, `mediaType`, `title`, `poster`, `episodeId`, `season`, `episode`, `episodeTitle`, `watchedAt`, `durationSeconds`, `completed`.

### Collections

| Method | Path | Body | Response |
| --- | --- | --- | --- |
| GET | `/api/collections` | — | `Collection[]` |
| POST | `/api/collections` | `{ "name": string, "description"?: string }` | `Collection` |
| PATCH | `/api/collections/{id}` | `{ "name"?: string, "description"?: string }` | `Collection` |
| DELETE | `/api/collections/{id}` | — | `{ "deleted": boolean }` |
| POST | `/api/collections/{id}/items` | `CollectionItemRequest` | `Collection` (enriched) |
| DELETE | `/api/collections/{id}/items/{media_type}/{media_id}` | — | `Collection` (enriched) |

`Collection`: `{ id, name, description, createdAt, updatedAt, items: MediaSummary[] }`. `CollectionItemRequest`: `mediaId`, `type`, `name?`, `poster?`, `year?`, `addonId?` (captured at add time, so the collection still renders if the source add-on is removed).

## Add-ons

| Method | Path | Body / query | Response |
| --- | --- | --- | --- |
| GET | `/api/addons` | — | `InstalledAddon[]` sorted by name then id |
| POST | `/api/addons` | `{ "manifestUrl": string }` (≤ 2048 chars) | `InstalledAddon` |
| PATCH | `/api/addons/{id}` | `AddonConfigUpdate` | `InstalledAddon` |
| DELETE | `/api/addons/{id}` | — | `{ "removed": boolean }` |
| POST | `/api/addons/{id}/health` | — | `AddonHealth` |
| POST | `/api/addons/health` | — | `AddonHealth[]` |
| GET | `/api/addons/registry` | `refresh=1` or `true` forces a rebuild | `RegistryAddon[]` |

- **Install** accepts `https://host/manifest.json`, `https://host` or `https://host/` (path prefixes such as `https://host/abc123` are supported; query strings are preserved on the manifest fetch but never copied to resource requests). The manifest is fetched, validated and persisted; installing the same manifest id from a different URL refreshes the record; the same URL again → 409 `conflict`.
- `AddonConfigUpdate`: `{ "enabled"?: bool, "permissions"?: { "network": bool, "allowedResources": string[] }, "config"?: object }`. Setting `permissions.network=false` or `enabled=false` forces status `disabled`; enabling with network permission re-checks health best-effort.
- `InstalledAddon`: `id`, `name`, `version`, `description`, `logo`, `background`, `url` (base URL), `manifestUrl`, `manifest`, `enabled`, `status` (`connected|degraded|unreachable|disabled`), `lastError`, `lastCheckedAt`, `installedAt`, `permissions`, `config`, `configuredUrl`.
- `AddonHealth`: `addonId`, `healthy`, `status`, `manifestVersion`, `installedVersion`, `updateAvailable`, `latencyMs`, `error`, `checkedAt`.
- **Registry**: combines the three curated URLs with `addon_catalog` listings from installed add-ons, verifies every candidate by fetching its manifest live, drops failures, and returns at most 60 entries sorted `curated` → `official` → `community`. The response is cached in memory for **5 minutes**; cached entries get `installed` / `installedEnabled` recomputed from the current installed set on every request. Building the registry has a 75 s timeout and each add-on manifest fetch uses the configured add-on timeout. `RegistryAddon`: `id`, `name`, `version`, `description`, `logo`, `manifestUrl`, `resources`, `types`, `catalogs`, `installed`, `installedEnabled`, `source`, `reachable`, `error`.

Protocol details, limits and permission rules: [`ADDONS.md`](ADDONS.md).

## Providers

| Method | Path | Body | Response |
| --- | --- | --- | --- |
| GET | `/api/providers` | — | `ProviderRecord[]` |
| POST | `/api/providers` | `ProviderUpsert` | `ProviderRecord` (id `prov_<uuid>`) |
| PUT | `/api/providers/{id}` | `ProviderUpsert` | `ProviderRecord` |
| DELETE | `/api/providers/{id}` | — | `{ "removed": boolean }` |

`ProviderUpsert`:

```json
{ "kind": "directUrl", "name": "My Server", "config": { /* kind-specific */ }, "enabled": true, "priority": 10 }
```

Validation (`400 validation_failed` unless noted): `name` non-empty and ≤ 80 chars; `priority` integer −100..=100; `config` must be a JSON object; the record is also validated by constructing the provider (`InvalidInput` → 400 `invalid_input`) — invalid DirectUrl/entries/template or LocalLibrary roots are rejected. See [`PROVIDERS.md`](PROVIDERS.md) for config schemas.

`ProviderRecord`: `id`, `kind` (`directUrl|localLibrary`), `name`, `config`, `enabled`, `priority`, `createdAt`.

## Settings

| Method | Path | Body | Response |
| --- | --- | --- | --- |
| GET | `/api/settings` | — | `Settings` |
| PUT | `/api/settings` | `Settings` | Validated, normalised `Settings` |

`Settings` top-level sections and validation:

| Section | Fields (defaults) | Rules |
| --- | --- | --- |
| `general` | `language` (`"en"`), `defaultPage` (`"home"`), `startupBehavior` (`"home"`), `resumeLastSession` (`false`) | language 1–16 chars; defaultPage `home|discover|library`; startupBehavior `home|restore_last`. |
| `playback` | `preferredQuality` (`"auto"`), `preferredAudioLanguage` (`"en"`), `subtitleLanguage` (`""`), `playerEngine` (`"embedded"`), `resumeBehavior` (`"always"`), `autoPlayNext` (`true`), `subtitleScale` (`100`), `completedThreshold` (`92`), `skipSeconds` (`10`), `skipLongSeconds` (`30`) | quality `auto|4k|2160p|1080p|720p|480p`; engine `embedded|auto|mpv` (`embedded` is default; `auto` falls back to mpv when embedded start fails); resume `always|ask|never`; scale 75–200; threshold 80–99; skipSeconds 1–120 (←/→ and skip buttons); skipLongSeconds 5–600 (Shift+←/→). Missing fields in older settings default safely. |
| `streaming` | `autoSelectSource` (`true`), `maxQuality` (`"auto"`), `preferredLanguages` (`["en"]`), `sourcePreferences` (default order), `torrentDownloadDir` (`""`), `torrentMaxDownloadKbps` (`null`), `torrentMaxUploadKbps` (`0`), `torrentListenPort` (`null`), `torrentStopAfterPlayback` (`true`), `torrentPieceDeadlineMs` (`30000`), `addonTimeoutSeconds` (`20`) | maxQuality as above; languages deduped/trimmed, cap 12, each ≤ 24 chars; sourcePreferences deduped, default if empty; download dir ≤ 500 chars; download cap `null` or 64..=10 000 000; **upload cap forced to 0**; listen port `null` or 1024–65535; piece deadline clamped 5000–120000; add-on timeout clamped 5–120. |
| `addons` | `autoCheckUpdates` (`true`), `healthCheckIntervalMinutes` (`120`), `allowLocalNetworkAddons` (`false`) | interval clamped 5–1440; timeout/local-network changes take effect after restart. |
| `appearance` | `theme` (`"dark"`), `accentColor` (`"#E50914"`), `posterSize` (`"md"`), `reduceMotion` (`false`), `tvMode` (`"auto"`), `showTitlesOnCards` (`true`), `backdropQuality` (`"high"`) | theme `dark|black`; accent `#RRGGBB` (uppercased); posterSize `sm|md|lg`; tvMode `auto|on|off`; invalid backdropQuality falls back to `high`. |
| `privacy` | `saveWatchHistory` (`true`), `saveSearchHistory` (`true`), `recentlyWatchedOnHome` (`true`), `analyticsEnabled` (`false`) | `analyticsEnabled` is a local-only placeholder; LAFLIX has no telemetry endpoint. |

Side effects of `PUT /api/settings`: live-applies `streaming.torrentMaxDownloadKbps` to the torrent session limiter. `streaming.addonTimeoutSeconds` and `addons.allowLocalNetworkAddons` are only read at startup.

## Storage, backup & privacy

| Method | Path | Body | Response |
| --- | --- | --- | --- |
| GET | `/api/storage` | — | `StorageReport` |
| POST | `/api/storage/cache/clear` | — | `{ "clearedEntries": number, "storage": StorageReport }` |
| GET | `/api/backup` | — | `BackupPayload` (version 2; providers include decrypted header values) |
| POST | `/api/backup` | `BackupPayload` (versions 1–2) | `{ "watchlist": n, "favorites": n, "progress": n, "collections": n, "watchHistory": n, "searchHistory": n, "addons": n, "providers": n, "settingsApplied": bool }` |
| POST | `/api/privacy/clear-activity` | — | `{ "cleared": true }` — deletes watch history, playback progress and search history |
| POST | `/api/privacy/reset` | `{ "confirm": true, "keepAddons"?: true, "keepProviders"?: true }` | `{ "reset": true }` |

`StorageReport`: `dataDir`, `cacheDir`, `downloadDir`, `databaseBytes`, `cacheBytes`, `downloadsBytes`, `subtitleCacheBytes`, `metadataCacheEntries`, `metadataCacheBytes`.

`BackupPayload`: `{ version: 2, exportedAt, watchlist: MediaRefRequest[], favorites: MediaRefRequest[], progress: BackupProgressRow[], collections: { name, description?, items: MediaRefRequest[] }[], watchHistory: BackupHistoryRow[], searchHistory: { query, searchedAt }[], addons: InstalledAddon[], providers: ProviderRecord[], settings?: Settings }`. `BackupHistoryRow` = `{ mediaId, type, title, poster?, episodeId?, season?, episode?, episodeTitle?, watchedAt, durationSeconds?, completed }`. Version 1 files omit the four v2 arrays and still import (defaults to empty).

- Import rejects versions outside 1–2 (400 `validation_failed`), more than 100 000 combined rows, more than 500 add-ons, invalid embedded settings, invalid sections (empty media ids, negative/non-finite progress, add-ons without id/manifest URL), or invalid providers (missing/oversized id, name, priority, config validated with `validate_provider_record`) — all validated **before** any mutation. Provider headers must be plaintext `value`; foreign `valueSealed` blobs are rejected. It merges: existing rows updated in place, collections matched by name, add-ons upserted (manager reloaded), providers upserted with their header values re-sealed using this device's secret key, watch history de-duplicated on `(media, episode, watchedAt)`, search history keeps the newest timestamp per query, nothing deleted. `watchHistory` and `searchHistory` counts report only rows actually inserted/updated. The GET export decrypts provider header values into the file and omits any header whose sealed value cannot be opened with this device's key.
- `privacy/clear-activity` clears `playback_progress`, `watch_history` and `search_history` (the Settings → Privacy panel also offers clearing search history on its own via `DELETE /api/search/history`).
- `privacy/reset` requires `confirm: true`. It deletes watchlist, favorites, progress, history, collections, search history, metadata cache and settings; optionally removes all installed add-ons (`keepAddons=false`) and providers (`keepProviders=false`). Add-ons and providers are kept by default. It does not delete downloaded files or the SQLite file.
- `storage/cache/clear` deletes rows from `cache_metadata` (metadata cache) and returns the cleared count plus a fresh report. It does not delete subtitle cache files or torrent files.

## Torrent range bridge (separate listener)

The torrent engine runs a second loopback-only HTTP server on its own ephemeral port. It is **not** under `/api`, has no bearer-token middleware, and is not listed in the frontend client. It is reached only through the random `stream_url` issued by `/api/play` / `GET /api/torrents`.

| Method | Path | Result |
| --- | --- | --- |
| GET / HEAD | `/stream/{id}/{token}` | `200` full representation or `206 Partial Content` for a single `Range: bytes=…` (closed `a-b`, open `a-`, suffix `-n`); headers `Accept-Ranges: bytes`, `Content-Length`, `Content-Type`, and `Content-Range` for 206. |
| other methods | `/stream/{id}/{token}` | `405 Method Not Allowed` |
| wrong id or token | — | `404 Not Found` (constant-time token comparison) |
| malformed, multi-range or unsatisfiable range | — | `416 Range Not Satisfiable` with `Content-Range: bytes */<total>` |
| stream open failure | — | `503 Service Unavailable` |

`id` is the normalized 40-hex v1 info hash. `token` is 32 hex characters generated per torrent.
