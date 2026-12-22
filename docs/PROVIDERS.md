# Stream Providers & Resolver

LAFLIX never ships source URLs. Every stream candidate comes from one of three providers:

| Provider | Always present? | Where it comes from |
| --- | --- | --- |
| **Add-on streams** (`AddonStreamsProvider`, id `addons`, kind `addon`) | Yes — exactly one instance | Enabled add-ons with network permission, `stream` resource permission and manifest support for the requested type/id. |
| **Direct URL** (`DirectUrlProvider`, kind `direct_url`) | Only when you create one | User-configured URL template and/or per-title entries stored in SQLite. |
| **Local Library** (`LocalLibraryProvider`, kind `local_library`) | Only when you create one | User-configured folders scanned for matching media files. |

Sources: `crates/laflix-providers`, `crates/laflix-resolver`, `crates/laflix-core/src/models/provider.rs`, `crates/laflix-api/src/routes/streams.rs`, `providers.rs`.

## How a resolve request is built

`GET /api/streams/{media_type}/{id}` (see [`API.md`](API.md)) builds a `ProviderRequest`:

| Field | Value |
| --- | --- |
| `media_type` | Path `media_type` (`movie`, `series`, `anime`, …). |
| `media_id` | `episode_id` if supplied; else `{id}:{season}:{episode}` when the request carries both season and episode for an episodic type (`series`, `anime`, `tv`, `channel`); else `{id}`. |
| `title` | Resolved metadata title, else query `title`, else `id`. |
| `year` | Metadata year (or first 4 digits of `releaseInfo`), else query `year`. |
| `season`, `episode` | Query values. |
| `imdb_id` | Always the path `id` (base id), e.g. `tt0816692`. |

The metadata lookup is best-effort: if no metadata add-on knows the title, the request still resolves using the query fallbacks.

## Provider ordering

`ProviderRegistry::build(addons, records)` returns:

1. The single `AddonStreamsProvider` (always first).
2. Each **enabled** user `ProviderRecord` sorted by `priority` **descending**, then `id` ascending.

Invalid provider records (for example a hand-edited database row with a bad config) are logged and skipped; they never fail the whole request. Disabled records are skipped. All providers are queried concurrently by the resolver; individual provider failures become entries in `warnings`.

The `priority` field on a user provider is an integer from **−100 to 100** (API validation). It controls provider order only; final ordering of candidates is done by the resolver score.

---

## DirectUrl provider

`kind: "directUrl"`. Config JSON (`DirectUrlProviderConfig`):

| Field | Type | Default | Meaning |
| --- | --- | --- | --- |
| `urlTemplate` | string \| null | `null` | Template for any request not matched by an entry. Must be empty/null or start with `http://` / `https://`. |
| `entries` | array | `[]` | Per-title overrides. If **any** entry matches the request, only entries are used and the template is skipped. |
| `mode` | string | `"auto"` | `"auto"` detects HLS/DASH by URL path extension: `.m3u8` → HLS, `.mpd` → DASH, anything else → HTTP. `"http"`, `"hls"` or `"dash"` force that source type. Case-insensitive; unknown → validation error. |
| `quality` | string \| null | `null` | Quality label attached to candidates when the matched entry has none (e.g. `"1080p"`, `"4K"`). |
| `language` | string \| null | `null` | Language label attached when the entry has none (e.g. `"English"`). |
| `headers` | array of `{ "name", "value" }` | `[]` | Extra HTTP headers sent with the stream request. Values are sealed at rest (AES-256-GCM) in SQLite and forwarded to mpv as `http-header-fields` — see the note below. |

`entries[]` objects (`DirectUrlEntry`):

| Field | Type | Required | Meaning |
| --- | --- | --- | --- |
| `matchId` | string | yes | Matched case-insensitively against `media_id` **or** `imdb_id`. Empty → validation error. |
| `mediaType` | string \| null | no | When set, must equal the request type (case-insensitive). |
| `season` | integer \| null | no | When set, request `season` must equal it. |
| `episode` | integer \| null | no | When set, request `episode` must equal it. |
| `url` | string | yes | Absolute `http(s)` URL with a host. Invalid URL → validation error. |
| `quality` | string \| null | no | Overrides config `quality`. |
| `language` | string \| null | no | Overrides config `language`. |

### Validation at save time (`POST`/`PUT /api/providers`)

A DirectUrl record is rejected (400 `invalid_input`) when:

- the record kind is not `directUrl` or `config` does not deserialize as a `DirectUrlProviderConfig`,
- `mode` is not `auto`/`http`/`hls`/`dash`,
- any entry has an empty `matchId` or a URL that is not `http(s)` with a host,
- `urlTemplate` is present but blank, does not start with `http://`/`https://`, or a sample render (using `movie / tt0000000 / SampleTitle / S01E01`) does not produce a valid http(s) URL with a host.

### Template placeholders

Rendering is **single pass**; braces introduced by substituted values are never re-expanded.

| Placeholder | Replacement |
| --- | --- |
| `{id}` | `imdb_id` when present and non-empty, otherwise `media_id`. |
| `{imdb_id}` | Same value as `{id}` (falls back to `media_id` when no imdb id). |
| `{type}` | `media_type` (e.g. `movie`, `series`). |
| `{season}` | Season number. If the template contains `{season}` and the request has no season, the template is **skipped** (no candidate, not an error). |
| `{episode}` | Episode number. Same skip rule as `{season}`. |
| `{title}` | Request title, percent-encoded (spaces become `%20`, not `+`). |

Unknown placeholders such as `{quality}` and unbalanced `{` are left verbatim; the resulting URL is validated and skipped with a warning if invalid. Successful candidates get `behaviorHints.filename` from the last URL path segment.

Candidate shape: `id = "{providerId}:{entryIndex}:{shortHash(url)}"` for entries (`{providerId}:0:{shortHash(url)}` for a template render), `sourceType` from `mode`, `title = "{providerName} — {quality or source-type label}"`, `description = "Direct URL provider · {label}"`, `availability = "unverified"`, `compatibility = "unknown"` (the resolver fills it), `score = 0.0`. `shortHash` is the first 8 hex characters of FNV-1a 64-bit over the URL.

### Examples

> **Example URLs only.** `media.example` and `cdn.example` are documentation placeholders (RFC 2606 style) and do not resolve to real content. Replace them with URLs from a service, server or files you are entitled to use. LAFLIX does not provide or endorse any source.

**Per-title entries** (movies and episodes):

```json
{
  "kind": "directUrl",
  "name": "My Own Server",
  "enabled": true,
  "priority": 10,
  "config": {
    "mode": "auto",
    "quality": "1080p",
    "language": "English",
    "entries": [
      {
        "matchId": "tt0816692",
        "mediaType": "movie",
        "url": "https://media.example/movies/interstellar.mp4"
      },
      {
        "matchId": "tt0944947",
        "mediaType": "series",
        "season": 1,
        "episode": 1,
        "url": "https://media.example/shows/got-s01e01.m3u8",
        "quality": "720p"
      }
    ]
  }
}
```

**Template** for a personal server keyed by IMDb id (`{season}`/`{episode}` templates only produce candidates for series requests that carry both numbers):

```json
{
  "kind": "directUrl",
  "name": "Home HLS",
  "enabled": true,
  "priority": 5,
  "config": {
    "urlTemplate": "https://media.example/stream/{type}/{imdb_id}/s{season}e{episode}.m3u8",
    "mode": "auto",
    "quality": "1080p"
  }
}
```

**Template** with a title search endpoint:

```json
{
  "kind": "directUrl",
  "name": "Library Search",
  "enabled": true,
  "priority": 0,
  "config": {
    "urlTemplate": "https://media.example/play?title={title}&id={id}&type={type}",
    "mode": "http"
  }
}
```

**Headers (sealed and forwarded):** `"headers": [{ "name": "Authorization", "value": "Bearer …" }]` accepts arbitrary HTTP headers for authenticated direct streams. At rest, `POST/PUT /api/providers` seals each `value` with AES-256-GCM (`laflix-api/src/secrets.rs`, key in `<data>/secret.key`) and stores `valueSealed` instead of plaintext. `GET /api/providers` returns the decrypted config for the authenticated local UI; `PlayerController` decrypts the chosen provider's headers and passes them to mpv via `http-header-fields`. Header values are never embedded in `StreamCandidate` or exposed to add-ons. Legacy records with plaintext `value` fields keep working and are sealed on their next save.

---

## Local Library provider

`kind: "localLibrary"`. Config JSON (`LocalLibraryProviderConfig`):

| Field | Type | Default | Meaning |
| --- | --- | --- | --- |
| `roots` | string[] | — | At least one non-empty folder path. Surrounding whitespace is trimmed; duplicate roots are scanned once. Roots are **not** required to exist at save time. Absolute paths are recommended. |
| `recursive` | boolean | `true` | Descend into subfolders. |

### Scan limits

- Runs on a blocking worker thread (`spawn_blocking`) per resolve call; nothing is indexed ahead of time.
- Recursion stops below **depth 6** relative to each root (files at depth 6 are included, depth 7 is not visited).
- At most **20 000** files are inspected across all roots of one request.
- Symlinks (files and directories) are skipped. Missing or non-directory roots and unreadable entries are skipped with a warning/debug log.
- At most **50** matching candidates are returned, sorted by filename (case-insensitive, then exact, then full path).

### Supported extensions

Case-insensitive: `mp4`, `mkv`, `webm`, `avi`, `mov`, `m4v`, `ts`, `m2ts`, `flv`, `wmv`, `mpg`, `mpeg`, `ogv`, `3gp`. Other files (including `.srt`, `.jpg`, `.nfo`) are ignored.

### Matching rules

Matching is done against the filename stem (extension removed), lowercased:

**Title**

1. Tokenise the requested title on non-alphanumeric characters. Drop tokens shorter than 2 characters and the stopwords `the, a, an, of, and, or, to, in, on, for, with, at, by, from`. Deduplicate.
2. Every remaining title token must appear as a whole token in the filename stem.
3. Fallback: if the compact alphanumeric title is at least 4 characters long and appears as a substring of the compact filename stem, the file matches even when token boundaries differ (`Spider-Man: No Way Home` ↔ `SpiderMan.No.Way.Home`).
4. Degenerate titles with no meaningful tokens (e.g. `"The"`, `"It"` is a single token of length 2 so it stays meaningful) require the compact title (≥ 2 chars) to appear in the stem, so a punctuation-only title never matches everything. `It` matches the token `It`, not `Little`.

**Year**

- A 4-digit standalone year in the request (1900–2099, first one found) enables the check. Resolution-like tokens (`1920x1080`, `1080p`) are never treated as years.
- Files with **no** year token pass. Files with one or more year tokens pass if one equals the requested year; a file tagged only with a different year is rejected. If the request has no parsable year, the check is skipped.

**Episodes**

| Request | Rule |
| --- | --- |
| `season` and `episode` both present | Filename must encode exactly that pair as `S01E02`, `1x02`, or `Season 1 … Episode 2` (zero padding optional; episode numbers up to 3 digits). |
| Episodic type (`series`, `anime`, `tv`, `channel`) without a full season+episode pair | Files carrying **any** episode marker (`SxxExx`, `NxNN`, `Season N … Episode M`) are rejected; plain files match. |
| Non-episodic (`movie`, `other`, …) | Episode markers are ignored. |

### Candidate shape

- `sourceType = "local"`, `url = <absolute file path>`, `availability = "available"` (the file existed during the scan; the resolver re-checks on disk and flips it to `"unavailable"` with note `file not found` if it vanished).
- `id = "{providerId}:{shortHash(url)}"`.
- `title` = filename; `quality` / `resolution` parsed from the filename (`2160p`/`4K`/`UHD` → resolution `2160p`, quality `4K`; `1080p`, `720p`, etc.); `video_codec` parsed when present (`H.264`, `H.265`, `AV1`, …); `sizeBytes` + `sizeText`.
- `compatibility = "unknown"` from the provider; filled in by the resolver.

### Example

```json
{
  "kind": "localLibrary",
  "name": "Movies & Shows",
  "enabled": true,
  "priority": 20,
  "config": {
    "roots": ["D:\\Media\\Movies", "D:\\Media\\Shows"],
    "recursive": true
  }
}
```

---

## Add-on streams normalisation

Each Stremio stream object is converted into a `StreamCandidate` (`normalize_stremio_stream`):

| Stremio fields | Candidate |
| --- | --- |
| `infoHash` only (hex or base32, any case) | `source_type = "magnet"`, `info_hash` lowercased, `url = "magnet:?xt=urn:btih:{hash}"` keeping the original hash spelling. |
| `url` is a `magnet:` URI | `source_type = "magnet"`, `url` kept, `info_hash` lowercased and extracted from `xt=urn:btih:` when present. |
| `infoHash` + `url` ending `.torrent` | `source_type = "torrent"`, both `url` and `info_hash` kept. Playback uses the info hash; the `.torrent` URL itself is never fetched. |
| `url` http(s) ending `.torrent` **without** `infoHash` | `source_type = "torrent"`, `url` kept, no hash → playback fails as `unsupported` (`.torrent` file URLs are not fetched). |
| `url` http(s) `.m3u8` / `.mpd` / other | `hls` / `dash` / `http` (extension checked on the URL path, ignoring query and fragment). |
| `url` non-http(s) (not magnet) with `ytId` | `external`, `url = "https://www.youtube.com/watch?v={ytId}"`. |
| `ytId` only | `external`, `url = "https://www.youtube.com/watch?v={ytId}"`. |
| nothing usable / unsupported scheme with no fallback | `unknown`, no URL, `availability = "unavailable"`. |

- `title` = stream `title`, else `name`, else `"Untitled source"`; `description` is carried through.
- Resolution/quality, codecs, language and size are parsed from `name`, `title`, `description` and `behaviorHints.filename`:
  - resolution tiers (checked in this order, standalone tokens only): `2160p|4k|uhd` → resolution `2160p` / quality `4K`, `1440p`, `1080p|fhd` → `1080p`, `720p`, `480p`, `360p`.
  - video codec: `HEVC`, `H.264`, `AV1`, `XviD`; audio codec: `E-AC-3`, `TrueHD`, `DTS`, `AC-3`, `AAC`, `Opus`, `FLAC`.
  - language: detected from language names/codes in the same text.
  - size: `behaviorHints.videoSize` (bytes) wins over an emoji size hint like `💾 1.4 GB`; the parsed text is `sizeText`.
  - seeders: parsed from `name`/`title`/`description` (`👤 123`, `seeders: 12`, `1500 seeders`), clamped to `u32`.
- `behaviorHints` (`filename`, `bingeGroup`, `videoSize`, `videoHash`) and any `subtitles` array on the stream are carried through.
- `availability`: `unverified` for `http`, `hls`, `dash`, `magnet`, `torrent` and `external`; `unavailable` for `local`, `personalMedia` and `unknown`. Nothing is probed here.
- Add-on stream candidates start with `compatibility = "unknown"`, `score = 0.0`, `provider_id = "addon:{addonId}"`, `provider_name = addon.name`, `addon_id = addon.id`, and `id = "addon:{addonId}:{index}:{shortHash(url|info_hash|name|title)}"` (index is the position in the add-on's response, so ids stay stable across calls).

Stream entries without `url`, `ytId` or `infoHash` are dropped client-side. At most 200 streams are kept per add-on response. Each stream add-on gets **20 seconds**; if every attempted add-on fails the provider returns an error that is surfaced in `warnings`.

---

## Resolver: compatibility, dedupe, scoring and recommendation

`Resolver::resolve` queries all providers concurrently, tolerates failures (one warning per failing provider: `"{provider name}: {error}"`), then calls `Resolver::finalize`.

### Compatibility

Computed from the local engine capabilities (`mpvAvailable`, `torrentEngineAvailable`):

| Source type | Compatibility |
| --- | --- |
| `http`, `hls`, `dash`, `local`, `personalMedia` | `supported` if mpv is available; otherwise `unavailable` with note `mpv playback engine not found`. |
| `magnet`, `torrent` | `supported` only when **both** mpv and the torrent engine are available. Otherwise `unavailable` with a note naming each missing piece (`mpv playback engine not found; torrent engine not available`). |
| `external` | `unknown` with note `external target — LAFLIX cannot verify playability`; never recommended. |
| `unknown` | `unknown` with note `unknown source type — LAFLIX cannot verify playability`; never recommended. |

Additional rules:

- A `local` candidate whose path no longer exists on disk becomes `availability = "unavailable"`, `compatibility = "unavailable"`, note `file not found`.
- Any candidate with `availability = "unavailable"` is forced to `compatibility = "unavailable"`.

### Dedupe

Key: `(source_type, target, quality, resolution)` where `target` is the trimmed `url`, or `info_hash` when there is no URL, or empty. For duplicates the candidate with more seeders wins (missing = 0); ties go to the larger `size_bytes` (missing = 0); full ties keep the first candidate in provider order. Different source types are never merged.

### Scoring

Deterministic `f32`, rounded to 3 decimals:

| Factor | Points |
| --- | --- |
| Availability | `available` +40 · `unverified` +5 · `unavailable` −200 |
| Compatibility | `supported` +30 · `unknown` −10 · `unavailable` −200 |
| Source-type preference | For the first occurrence of the candidate's type in `streaming.sourcePreferences`: `(len − position) × 6`. Types not listed get 0. Default order: `http, hls, dash, magnet, torrent, personalMedia, local, external, unknown`. |
| Quality | If `preferred_quality` (from `streaming.maxQuality`) is set and not `auto`: exact match on `resolution` or `quality` after normalising `4k`/`uhd` → `2160p`, `fhd`/`fullhd`/`full hd` → `1080p` → **+25** (instead of the base below). Otherwise base by effective resolution (first of `resolution`, `quality`): `2160p` +8 · `1440p` +6 · `1080p` +10 · `720p` +5 · `480p` +2 · other 0. |
| Language | +12 if any entry in `streaming.preferredLanguages` matches the candidate `language` (case-insensitive or via canonical language code) or appears as a whole word in the title or description. Awarded once. |
| Seeders | `min(seeders, 5000) / 250` → up to +20. |
| Size | `size_bytes` present → +1. |
| Subtitles | Non-empty `subtitles` list → +2. |

Candidates are sorted by **score descending**, then **id ascending** (stable, deterministic tie-break).

### Recommended source

`recommended` is the id of the first candidate (in sorted order) that is all of:

1. `compatibility == "supported"`,
2. `availability != "unavailable"`,
3. carries a playable target: a non-empty `url`, or a torrent-like `info_hash` that is non-empty.

If no candidate qualifies, `recommended` is `null` — unverified, external or broken sources are never labelled as recommended. Whether the UI auto-starts the recommended source is controlled by `streaming.autoSelectSource`; the resolver always computes `recommended`.

### Notes on the contract

`docs/INTERNAL_CONTRACTS.md` predates the implementation and lists slightly different quality base points (`480p` 0, no 1440p row) and no `recommended` null rule details. The implementation in `crates/laflix-resolver/src/lib.rs` (and its tests) is authoritative: `480p` = +2, `1440p` = +6.
