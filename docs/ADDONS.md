# Stremio-Compatible Add-ons

LAFLIX consumes add-ons that speak the [Stremio add-on protocol](https://github.com/Stremio/stremio-addon-sdk). Add-ons are **data providers only**: LAFLIX fetches JSON from them, validates and normalises it, and never executes anything they return.

Source of truth: `crates/laflix-addons` (`client.rs`, `normalize.rs`, `manager.rs`, `net.rs`, `stream.rs`), `crates/laflix-metadata`, `crates/laflix-providers/src/addon_streams.rs`, `crates/laflix-api/src/routes/addons.rs`.

## Supported resources

| Resource | Used for | Request URL |
| --- | --- | --- |
| `catalog` | Catalogs, search, discover | `{base}/catalog/{type}/{id}.json` or `{base}/catalog/{type}/{id}/{extra}.json` |
| `meta` | Title details, episodes | `{base}/meta/{type}/{id}.json` |
| `stream` | Stream candidates | `{base}/stream/{type}/{id}.json` |
| `subtitles` | Subtitle track listing | `{base}/subtitles/{type}/{id}.json` or with extras `{base}/subtitles/{type}/{id}/{extra}.json` |
| `addon_catalog` | Add-on directory listings for the Add-on Store | `{base}/addon_catalog/{type}/{id}.json` |

The five resource names are the permission set (`ADDON_RESOURCES`): `catalog`, `meta`, `stream`, `subtitles`, `addon_catalog`.

## Manifest

```json
{
  "id": "com.linvo.cinemeta",
  "version": "2.0.4",
  "name": "Cinemeta",
  "description": "The official add-on for movie and series metadata.",
  "logo": "https://…/logo.png",
  "background": "https://…/background.jpg",
  "resources": [
    "catalog",
    { "name": "meta", "types": ["movie", "series"], "idPrefixes": ["tt"] }
  ],
  "types": ["movie", "series"],
  "catalogs": [
    {
      "type": "movie",
      "id": "top",
      "name": "Top",
      "genres": ["Action", "Drama"],
      "extra": [{ "name": "search" }, { "name": "genre", "options": ["Action", "Drama"] }, "skip"]
    }
  ],
  "idPrefixes": ["tt"],
  "addonCatalogs": [],
  "behaviorHints": { "adult": false, "p2p": false, "configurable": false, "configurationRequired": false },
  "config": [{ "key": "…", "type": "text", "title": "…", "default": "…", "options": [], "required": false }],
  "contactEmail": "…"
}
```

### Fields LAFLIX reads

| Field | Notes |
| --- | --- |
| `id` | Required. Must match `^[A-Za-z0-9._-]{1,128}$`. Used as the installed add-on primary key. |
| `version` | Required. Must match `^\d+(\.\d+){0,3}([-+][A-Za-z0-9.-]+)?$`. |
| `name` | Required, 1–120 characters, no control characters. |
| `description` | Optional; trimmed and truncated to 4096 characters. |
| `logo`, `background` | Optional URLs, kept up to 2048 characters. |
| `resources` | Required non-empty. Each entry is either a bare resource name or `{ name, types?, idPrefixes? }`. An absent/empty `types` or `idPrefixes` allows everything. |
| `types` | Declared media types (`movie`, `series`, `channel`, `tv`, …). Required when `catalogs` is non-empty. |
| `catalogs` | Up to **100** catalog definitions. Each has `type`, `id`, optional `name`, `genres`, `extra` (strings or `{ name, options, isRequired, optionsLimit }`), plus legacy `extraSupported`/`extraRequired`. `supported_extras()` merges `extra` names with `extraSupported`; `genre` option lists feed the Discover filter UI. |
| `addonCatalogs` | Up to **50** catalog definitions describing `addon_catalog` listings (same item shape). |
| `idPrefixes` | Top-level id prefix filter; a resource entry's own `idPrefixes` takes precedence for that resource. |
| `behaviorHints` | Parsed (`adult`, `p2p`, `configurable`, `configurationRequired`); informational. |
| `config` | Accepts the array form (`[{ key, type, title, default, options, required }]`) or an object keyed by field name. Normalised into `configFields()` for the Configure dialog. |
| `contactEmail` | Optional; trimmed. |

Unknown fields are ignored. Manifests are re-validated after sanitising; malformed JSON or wrong types produce an `upstream_error`; rule violations produce `validation_failed`.

### URL handling

**Manifest URL normalisation** (`normalize_manifest_url`) accepts:

- `https://host`
- `https://host/`
- `https://host/manifest.json`
- `https://host/some/path` → `https://host/some/path/manifest.json`
- `https://host/abc123/manifest.json` (hosted configured add-ons)
- Query strings are preserved on the manifest URL (`?token=…`); fragments are rejected.

Rejected: schemes other than `http`/`https`, embedded credentials (`user:pass@`), missing host, fragments, unparsable URLs.

**Base URL** (`derive_base_url`) = origin + path with `/manifest.json` and the query stripped. Example: `https://example.com/abc123/manifest.json` → `https://example.com/abc123`. Resource requests never carry the manifest URL's query string.

**Resource URLs** (`build_resource_url`):

```
{base}/{resource}/{type}/{id}.json                          (no extras)
{base}/{resource}/{type}/{id}/{encoded-extra}.json          (extras)
```

- `type` and `id` are percent-encoded as single path segments (RFC 3986 unreserved characters pass through; spaces become `%20`; `:` becomes `%3A`, e.g. `tt0944947%3A1%3A2`).
- `extra` pairs are encoded as `key=value&key2=value2` with both sides percent-encoded; spaces are `%20`, never `+`; pairs with empty keys are skipped; order is preserved.
- Example: `search=the matrix` + `genre=Sci-Fi & Fantasy` → `search=the%20matrix&genre=Sci-Fi%20%26%20Fantasy`.

`encode_component` is also used for extras.

## Response caps and limits

Every response is fetched through `laflix-security` and rejected if it exceeds its cap (declared `Content-Length` or streamed bytes):

| Payload | Cap |
| --- | --- |
| Manifest | 512 KiB |
| Catalog page | 16 MiB |
| Meta detail | 16 MiB |
| Streams | 16 MiB |
| Subtitles listing | 4 MiB |
| `addon_catalog` listing | 2 MiB |
| Subtitle file download (automatic pickup) | 4 MiB |
| Subtitle file download (`/api/subtitles/convert`) | 8 MiB |
| Subtitle parser input | 8 MiB |

Structural limits after parsing:

| Item | Limit |
| --- | --- |
| Manifest catalogs / addon catalogs | 100 / 50 |
| Catalog items kept per page | 500 |
| Meta `videos` | 5000 |
| Meta `similar` | 50 |
| Trailer YouTube ids | 50 |
| Streams kept per `/stream` response | 200 |
| Subtitle references per response | 2000 |
| `addon_catalog` entries per response | 500 |
| Live registry result | 60 entries |
| `addon_catalog` calls during registry build | 24 total, 10 catalogs per add-on |
| Registry / search / meta concurrency | 8 / 8 / 4 |

Normalisation details: catalog/meta records without a non-empty `id` or `name` are dropped; `releaseInfo` yields the first 4-digit year in 1850–2100; `imdbRating` accepts string or number (empty string → none); `genres`/`genre` are merged; cast/director/writer accept string, array or `{name}` objects; metahub.space `/poster/small/` → `/poster/medium/` and `/background/medium/` → `/background/large/` tokens are upgraded (other hosts untouched); runtime numbers become `"{n} min"`; `trailers`/`trailerStreams` `ytId`/`source` populate `trailerYoutubeIds`.

## Installation lifecycle

`POST /api/addons { "manifestUrl" }` → `AddonManager::install`:

1. Normalise the manifest URL (above).
2. Fetch and validate the manifest through the SSRF-guarded client, using the configured add-on timeout.
3. Derive the base URL.
4. Upsert by **manifest id**:
   - **Already installed from the same manifest URL** → `409 conflict` (`add-on '<id>' is already installed`).
   - **Same id, different URL** → refresh manifest fields and URLs, keeping the user's `enabled` flag, permissions and config map. Status becomes `connected` (if enabled and network permission is on) or `disabled`.
   - **New** → `enabled: true`, `status: connected`, permissions `{ network: true, allowedResources: [] }` (all declared resources), empty config map, timestamps set.
5. Persist to SQLite (`addons` table) and update the in-memory map.

`DELETE /api/addons/{id}` removes the record; returns `{ "removed": false }` if it was not installed. No add-on files exist on disk.

### Permissions and configuration

- `permissions.network` is a hard prerequisite. With `network: false`, or `enabled: false`, the status is forced to `disabled` and every client call is refused (`permission_denied`).
- `permissions.allowedResources` empty means "every resource the manifest exposes". A non-empty list restricts the add-on to those resources.
- The client enforces, on every call: add-on enabled, network permission, resource permission, and manifest support for the resource/type/id (`supports_resource`). A catalog call also requires the `(type, id)` pair to exist in `manifest.catalogs`.
- **Config values** from the Configure dialog are stored in the add-on's `config` map. The add-on client does not append them to resource URLs. If an add-on needs configuration in its URL (the usual Stremio convention — path segments or query parameters), paste the configured manifest URL when installing, or reinstall with it (same manifest id from a new URL refreshes the record while keeping permissions/config).
- Permission/config edits (`PATCH /api/addons/{id}`) apply immediately to subsequent calls; enabling with network permission triggers a best-effort manifest probe.

### Health checks

`check_health` fetches the installed `manifestUrl`:

- If the fetch succeeds and the returned manifest `id` matches the installed id → `healthy: true`, status `connected`, latency recorded, `updateAvailable = manifest.version != installed.version`.
- If it fails (network, non-2xx, invalid manifest, id mismatch) → `healthy: false`, status `unreachable`, `lastError` set.
- Disabled add-ons report `healthy: false`, status `disabled`, without a network call.

`POST /api/addons/{id}/health` checks one; `POST /api/addons/health` checks all in name order. When `addons.autoCheckUpdates` is enabled, a background task runs `check_all_health` every `max(5, healthCheckIntervalMinutes)` minutes (default 120) if any add-on is enabled; the first run happens after one interval.

## Add-on Store registry

`GET /api/addons/registry` (optional `?refresh=1` or `?refresh=true`) builds the Browse tab:

1. **Curated candidates** (`source: "curated"`): three shipped, live-verified public manifests:
   - Cinemeta — `https://v3-cinemeta.strem.io/manifest.json`
   - OpenSubtitles v3 — `https://opensubtitles-v3.strem.io/manifest.json`
   - WatchHub — `https://watchhub.strem.io/manifest.json`
2. **Directory listings** (`official`, `community`, or other source tag): for installed add-ons that are enabled, have network permission, permit `addon_catalog` and declare the resource, LAFLIX requests each `(type, id)` in `manifest.addonCatalogs` via `fetch_addon_catalog`. Entries with a non-http(s) `transportName`, missing/invalid `transportUrl`, or missing listed manifest are skipped; duplicates by normalised manifest URL are dropped. Caps: at most 24 catalog requests total and 10 per add-on.
3. **Ordering and dedupe**: curated first, then `official`, then `community`, then anything else, each bucket sorted by manifest URL; the candidate list is capped at **60** entries.
4. **Live verification**: every candidate's manifest is fetched concurrently (8 at a time). Failures are dropped silently (logged at debug). The response never contains an entry whose manifest could not be fetched; `reachable` is `true` for all returned entries.
5. **Result**: entries sorted by source rank (`curated` → `official` → `community` → other), then name, then manifest URL; truncated to 60. `installed` / `installedEnabled` reflect the current installed set.

Caching: the API caches the registry in memory for **5 minutes** (`REGISTRY_CACHE_TTL`). Cached entries get `installed`/`installedEnabled` recalculated per request so installs, removals and toggles show up immediately. `refresh=1` rebuilds regardless of cache. Builds are bounded by a **75-second** overall timeout; each manifest fetch uses the configured add-on timeout.

The registry is a live directory, not a recommendation or safety rating. An add-on appearing there only means its manifest was reachable when the registry was built.

## URL and SSRF rules

All add-on traffic — manifest fetches, resource requests, registry verification, subtitle downloads and the subtitle convert route — goes through `laflix-security`:

- Scheme must be `http` or `https`; embedded credentials and port `0` are rejected.
- With the default policy (`addons.allowLocalNetworkAddons = false`), hostnames and resolved IPs in loopback, RFC 1918, CGNAT (`100.64.0.0/10`), link-local (`169.254.0.0/16`), multicast, reserved, unspecified, IPv6 unique-local (`fc00::/7`), link-local (`fe80::/10`), multicast (`ff00::/8`) and IPv4-mapped ranges are blocked, as are `localhost`, `*.localhost`, `*.local`, `*.internal`, `*.home.arpa`. Domain names are resolved before the request and every resolved address is checked.
- Redirects (max 5) are validated hop by hop; HTTPS → HTTP downgrades are always rejected.
- The local-network exception is read from settings at startup. Toggling it requires a backend restart to take effect.
- Requests use a 5 s connect timeout, per-request timeout (settings `streaming.addonTimeoutSeconds`, clamped 5–120 s; the metadata engine additionally caps its own calls at 5–60 s), gzip/deflate decoding and the `LAFLIX/0.1 (+https://github.com/laflix/laflix)` user agent.

## Failure behaviour

| Situation | Result |
| --- | --- |
| Manifest fetch/validation error | Install fails with `upstream_error` / `validation_failed`; nothing persisted. |
| Add-on disabled / no permission / manifest doesn't declare resource | `permission_denied` or `unsupported` at client layer; metadata engine skips the add-on. |
| One add-on times out during search/discover | Its section is skipped and a warning is added; other add-ons still return results. |
| Stream add-on fails, others succeed | Warnings collected at provider level; candidates from healthy add-ons returned. All attempted stream add-ons fail → provider error, surfaced in `warnings` of `/api/streams`. |
| Subtitle add-on fails/times out | Skipped (debug log); other tracks returned. |
| Registry candidate manifest fails | Dropped from the registry. |
| Registry build exceeds 75 s | `504 timeout`. |
