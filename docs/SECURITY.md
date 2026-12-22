# LAFLIX Security Model

This document describes the threat model and the controls actually implemented in the codebase at version 0.1.0. Where a control exists as a library primitive but is not wired into a feature yet, that is stated explicitly. For reporting a vulnerability and supported versions, see the root [`SECURITY.md`](../SECURITY.md).

## 1. What LAFLIX is (and is not)

LAFLIX is a single-user desktop application. It:

- runs a local HTTP API bound to `127.0.0.1` on an ephemeral port,
- stores all state in a local SQLite database and a local cache directory,
- talks to add-on servers and stream hosts that the user chooses,
- runs a BitTorrent session with uploads disabled,
- launches a local mpv process for playback.

It is **not** a server, has no user accounts, no cloud component, no remote configuration and **no telemetry endpoint**. The `analyticsEnabled` setting is a local-only preference that sends nothing.

## 2. Assets and trust boundaries

| Asset | Where it lives | Trust |
| --- | --- | --- |
| Per-run API bearer token | Process memory (Tauri: only in memory; standalone dev: also `<data>/dev-token`, mode `0600` on Unix) | Secret |
| User library, settings, add-on/provider configs | `<data>/laflix.db` | Private user data; DirectUrl provider headers are sealed (AES-256-GCM); other config is plaintext — protecting the file depends on OS permissions |
| SQLite database contents | `<data>/laflix.db` | Provider headers sealed with AES-256-GCM; other JSON plaintext (see §7) |
| Torrent downloads and partial files | `<data>/downloads` or configured folder | User data |
| Subtitle cache | `<cache>/subtitles/*.vtt` | Derived data |
| Add-on responses (manifest, catalog, meta, streams, subtitles, addon_catalog) | Network → memory | **Untrusted** |
| Stream URLs and torrent metadata | Network → memory | **Untrusted** |
| Imported backup JSON | User-selected file → HTTP request body | **Untrusted** |
| mpv binary | User-installed executable on disk | Trusted (same trust as any installed program) |

Trusted: the local user, the LAFLIX binaries, the user's mpv installation, the OS and the user-writable data directory. Everything fetched from the network is untrusted data.

## 3. Local API protection

Implementation: `crates/laflix-api/src/lib.rs`, `crates/laflix-api/src/error.rs`, `crates/laflix-security/src/lib.rs`.

- **Loopback only.** Both the Tauri shell and `laflix-server` bind `127.0.0.1` (`TcpListener::bind(("127.0.0.1", 0))`, or `LAFLIX_PORT` for the standalone server). No wildcard/`0.0.0.0` bind exists.
- **Bearer token.** `generate_token()` returns 32 random bytes from `ring::rand::SystemRandom`, hex-encoded (64 lowercase hex chars). Every route except `GET /api/health` is wrapped in `require_auth`, which requires `Authorization: Bearer <token>` and compares with `constant_time_eq` (fixed 64-byte loop XOR with `black_box`). Missing/wrong token → `401` with code `unauthorized`.
- **Token lifetime.** One token per process run. The Tauri shell hands it to the webview through the `api_bootstrap` command; the standalone dev server writes it to `<data>/dev-token` (created with mode `0600` on Unix) so Vite can read it. Files are removed on clean shutdown. The Tauri shell never writes token files.
- **CORS.** `CorsLayer` allows only `http://127.0.0.1:5173`, `http://localhost:5173`, `http://127.0.0.1:4173`, `http://localhost:4173`, `tauri://localhost`, `http://tauri.localhost`, `https://tauri.localhost`; headers `Authorization`, `Content-Type`, `Accept`; methods GET/POST/PUT/PATCH/DELETE/OPTIONS. Other web origins cannot read responses. The bearer token is not stored in cookies, so a cross-origin page cannot ride ambient credentials.
- **Request body cap.** `RequestBodyLimitLayer::new(8 * 1024 * 1024)` applies to every route (including unauthenticated `/api/health`). Oversized request bodies are rejected before handlers allocate.
- **Error shape.** `{ "error": { "code", "message", "status" } }`. Internal errors are rendered from `LaflixError` strings; no stack traces or file contents are returned.
- **Health endpoint.** `GET /api/health` is intentionally unauthenticated and returns only `{ status, name, version }`.

Residual exposure considered and accepted:

- Any process running as the same local user can likely read process memory, attach a debugger, or read `<data>/dev-token` while the standalone dev server runs. That is outside the boundary of a local desktop app; the token protects against network/web-origin access, not against a compromised local account.
- `GET /api/health` reveals that LAFLIX is running and its version to a local process that can reach loopback.

## 4. Outbound network requests & SSRF

Implementation: `crates/laflix-security/src/lib.rs` (`UrlPolicy`, `validate_url`, `validate_url_resolved`, `build_http_client`, `fetch_limited_bytes`, `validate_redirect`), `crates/laflix-addons/src/net.rs`.

### URL policy

Default: `allow_private_network = false`.

Rejected for every guarded request:

- schemes other than `http` / `https` (`file:`, `ftp:`, `data:`, `javascript:`, `ws:`, …),
- URLs with embedded credentials (`user:pass@`, bare `@` in the authority),
- port `0`,
- hosts without a hostname.

Blocked address ranges when private networks are disallowed (checked syntactically and after DNS resolution):

| Family | Ranges |
| --- | --- |
| IPv4 | `0.0.0.0/8`, `10.0.0.0/8`, `100.64.0.0/10` (CGNAT), `127.0.0.0/8`, `169.254.0.0/16` (link-local, cloud metadata), `172.16.0.0/12`, `192.168.0.0/16`, `224.0.0.0/4` (multicast), `240.0.0.0/4` (reserved), including IPv4-mapped/compatible forms |
| IPv6 | `::` (unspecified), `::1`, `fc00::/7` (unique local), `fe80::/10` (link-local), `ff00::/8` (multicast), IPv4-mapped → re-checked as IPv4 |
| Hostnames | `localhost`, `*.localhost`, `local`, `*.local`, `internal`, `*.internal`, `home.arpa`, `*.home.arpa` |

DNS resolution (`tokio::net::lookup_host`) happens before the request; if any resolved address is forbidden the request is blocked (`403 blocked_url`). IP literals are checked without resolving.

**User override:** the `addons.allowLocalNetworkAddons` setting sets `allow_private_network = true`, for users running add-ons on their own LAN. It is read **once at startup** when `AppState::initialize` builds the add-on manager and is not re-read on `PUT /api/settings`; changing it requires a restart. The setting is off by default and surfaced in Settings → Add-ons.

### Redirects and transport

- `reqwest` redirect policy validates every hop with the same URL policy, rejects HTTPS → non-HTTPS downgrades, and allows at most **5** redirects.
- Connect timeout: **5 s**. Per-request timeout: configured (add-on client: `streaming.addonTimeoutSeconds`, clamped 5–120 s; subtitle fetch 15–20 s).
- User agent `LAFLIX/0.1 (+https://github.com/l2place/laflix)`; gzip/deflate decoding.
- Non-2xx responses are errors (`upstream_error`).

### Response caps

`fetch_limited_bytes` rejects a declared `Content-Length` above the cap, never preallocates more than 64 KiB initially, and aborts while streaming if the body exceeds the cap:

| Call | Cap |
| --- | --- |
| Manifest / registry verification | 512 KiB |
| Catalog, meta, streams | 16 MiB |
| Subtitles listing | 4 MiB |
| `addon_catalog` listing | 2 MiB |
| Subtitle download (auto pickup) | 4 MiB |
| Subtitle download (`/api/subtitles/convert`) | 8 MiB |

### Guarded vs. user-directed requests

- **Guarded (SSRF policy applies):** every add-on request (manifest, catalog, meta, streams, subtitles, addon_catalog, registry verification) and every subtitle file download (auto pickup and `/api/subtitles/convert`).
- **User-directed playback targets (private networks permitted by design):** `POST /api/play` accepts the `StreamCandidate` from the client and validates its URL only for scheme/credentials (http/https allowed, private/loopback allowed) because a user's DirectUrl provider may legitimately point at a LAN media server (e.g. `http://192.168.1.10:8096/...`). Likewise `addSubtitle` commands accept http(s) URLs including LAN hosts. The API does not fetch these URLs itself; they are passed to mpv or (for torrent metadata) to the BitTorrent engine. A malicious local client already holds the token and can configure providers directly, so this does not cross a privilege boundary.
- **Local library files:** the Local Library provider reads only the directories the user configured, skipping symlinks.

## 5. Add-on sandbox (data-only)

- Add-ons are HTTP JSON endpoints. LAFLIX never downloads or executes add-on code, scripts, HTML or binaries.
- Manifests are validated before installation: id regex `^[A-Za-z0-9._-]{1,128}$`, version regex, name 1–120 chars without control characters, non-empty resources, types required with catalogs, catalogs capped at 100, addon_catalogs at 50, description truncated to 4096 chars.
- Payload normalisation treats every value defensively: unknown fields ignored, wrong types dropped, records without id/name dropped, lists clamped (500 catalog items, 5000 videos, 50 similar, 50 trailers, 200 streams, 2000 subtitle refs, 500 addon_catalog entries).
- Per-add-on permissions: network access is a hard prerequisite; each of the five resources (`catalog`, `meta`, `stream`, `subtitles`, `addon_catalog`) can be revoked individually. Disabled add-ons and add-ons without network permission make no requests.
- Registry: entries are only shown after a live manifest fetch succeeds; the store never fabricates listings. A registry entry is not a security endorsement.
- Failure isolation: a failing add-on contributes warnings, not crashes; malformed JSON yields `upstream_error`.

## 6. Torrent activity

- **No uploads.** `librqbit` is compiled with `--features disable-upload` (default features off), the session is created with `disable_upload: true`, and upload limits are never configured. Reported upload speed is hard-coded to 0 and the settings validator forces `torrentMaxUploadKbps` to 0.
- **Network exposure.** The librqbit listener binds `127.0.0.1:0`; no public inbound port is opened. DHT is enabled (outbound peer discovery) and no UPnP/NAT-PMP is configured. As with any BitTorrent client, peers and DHT nodes learn your IP address and the info hashes you look up.
- **Bridge auth.** The localhost range bridge serves only `GET`/`HEAD /stream/{id}/{token}`. The token is 128 random bits, unique per torrent, compared in constant time; unknown id or bad token → `404`. There is no listing endpoint on the bridge. Stream URLs are returned only through the authenticated API and the session's `streamUrl`.
- **Range handling.** Single-range only; malformed/multi-range/unsatisfiable → `416`. Other methods → `405`.
- **Cleanup confinement.** `stop(id, cleanup=true)` deletes files only if the torrent's output folder is inside the engine's download directory; otherwise it refuses and logs a warning. On exit, all torrents are stopped with cleanup.
- **Input validation.** Info hashes must be 40-hex or 32-base32 v1 hashes; v2-only magnets are rejected; metadata fetch is bounded to 30 s. Selected file indices are range-checked.

## 7. Secrets at rest

`laflix-security` implements:

- `load_or_create_key(path)`: reads or creates a 32-byte key file. Creation uses `create_new`, mode `0600` on Unix (explicit `set_permissions` afterwards as well), `sync_all`; concurrent creation is handled by re-reading.
- `seal_secret(key, plaintext, aad)` / `open_secret(key, token, aad)`: AES-256-GCM via `ring::aead` with a fresh random 12-byte nonce per seal. Output is base64 of `nonce || ciphertext || 16-byte tag`. Opening authenticates the AAD, nonce and tag and returns `validation_failed` on tampering, wrong key or wrong AAD.

**How 0.1.0 uses it.** `AppState::initialize` calls `load_or_create_key(<data>/secret.key)` on startup, so the 32-byte key file is created on first run (mode `0600` on Unix; on Windows it inherits the data directory's user ACL, like every other LAFLIX file).

- `crates/laflix-api/src/secrets.rs` seals every DirectUrl provider `headers[].value` with `seal_secret` using the AAD `laflix.provider.header.v1` before the provider record is written to SQLite. The stored JSON keeps the header `name` but replaces `value` with `valueSealed` (base64 of nonce ‖ ciphertext ‖ tag).
- Sealed values are opened only inside the local API process: `GET /api/providers` responses for the authenticated UI, provider validation before create/update, stream resolution (`laflix-providers`), and mpv's `http-header-fields` when the selected source comes from a DirectUrl provider.
- A value that cannot be decrypted (for example after the key file is replaced) is blanked with a warning instead of surfacing ciphertext. Legacy plaintext `value` entries still load and are sealed on the next save.
- Covered by unit tests in `laflix-api` (round-trip, idempotent sealing, wrong key → blank, legacy plaintext) and by the `laflix-it` integration test, which asserts the raw `providers.config_json` in SQLite contains no plaintext token while `GET /api/providers` returns it decrypted.

**Still plaintext in `<data>/laflix.db`:** add-on `config` maps, settings, non-header provider fields (`entries`, `urlTemplate`, etc.), and the rest of the library. Do not store unrelated credentials in those fields yet; sealing add-on config values is on the roadmap. Anyone who can read both `laflix.db` and `secret.key` can recover the sealed headers — rely on OS account separation and data-directory permissions.

## 8. Filesystem handling

- `ensure_within_root(root, candidate)` performs canonicalisation-based confinement: rejects empty paths, absolute paths, Windows prefixes, any `..` component, symlink escapes and dangling symlinks. It is implemented and unit tested; **no current API route accepts user-supplied relative paths**, so it is a library primitive for future features.
- `sanitize_filename` removes separators, control characters and Windows-forbidden characters (`< > : " | ? *`), trims trailing spaces/dots, prefixes Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`) with `_`, caps at 120 characters and falls back to `"file"`. It is used to build the auto-subtitle cache filename under `<cache>/subtitles/`.
- Auto-subtitle files are always written inside `<cacheDir>/subtitles/`; the filename is a single sanitized component.
- Local Library roots and the torrent download directory are user-configured settings. The provider skips symlinks during scans; cleanup is confined as described in §6.
- Delete operations: `privacy/reset` deletes rows in specific tables (add-ons/providers optionally), `storage/cache/clear` deletes metadata cache rows, and backup import only inserts/upserts. No API route deletes arbitrary files or directories.

## 9. Backups and imported data

- Backup import is JSON over the authenticated API, capped at 8 MiB by the body limit.
- Version must be 1 or 2; combined rows across watchlist, favorites, progress, collections, watch history, search history, add-ons and providers must be ≤ 100,000; add-ons are capped at 500. Settings and providers (name, priority, config object, id length) are validated before any mutation; add-on records are typed `InstalledAddon` with a required manifest.
- Embedded settings are parsed and validated **before** any database mutation; an invalid settings object rejects the whole import. The same `validate_settings` function used by `PUT /api/settings` runs here (including capping/forcing values).
- Import only merges: nothing is deleted. Media ids/types are validated on progress import; collections match by name. Stored URLs (`poster`) are rendered by the frontend as images under the Tauri CSP (`img-src` allows https/http/data/blob).
- Exports contain user library data, history, settings, installed add-on configs and providers **including decrypted header values** (e.g. `Authorization` tokens) so another device can re-seal them with its own `secret.key`. Headers that cannot be decrypted locally are omitted from the export (never exported blank). Imports reject any header carrying a foreign `valueSealed` blob and always seal from plaintext. Exports never contain the API token or `secret.key`. Backup/data files are unencrypted — treat them as secrets; the UI warns to keep them private.

## 10. Desktop shell specifics

- Tauri 2 with a single capability (`core:default`) and a strict CSP in `tauri.conf.json`:

  ```
  default-src 'self' customprotocol: asset:;
  connect-src 'self' ipc: http://ipc.localhost http://127.0.0.1:* ws://127.0.0.1:*;
  img-src 'self' asset: http://asset.localhost https: http: data: blob:;
  style-src 'self' 'unsafe-inline'; font-src 'self' data:;
  script-src 'self' 'unsafe-inline';
  media-src 'self' http: https: blob:
  ```

- Only two Tauri commands exist: `api_bootstrap` (returns the loopback URL + token) and `app_version`. No filesystem, shell or dialog plugins are enabled.
- The API listener is bound before the webview is created; the frontend never needs to discover an open port by scanning.
- On exit the shell stops the player and all torrents (cleanup) with bounded timeouts.

## 11. Frontend handling

- All API access funnels through `frontend/src/lib/api.ts`, which attaches the token only to requests to the bootstrapped base URL and surfaces structured errors.
- Bootstrap resolution prefers `window.__LAFLIX_BOOTSTRAP__`, then the Tauri `api_bootstrap` command, then the optional `LaflixAndroid` bridge, then build-time env, then the Vite dev middleware. A page that is not running inside LAFLIX/Tauri cannot obtain the Tauri token through the command (the command exists only in the Tauri IPC).
- React escapes rendered strings by default; add-on payloads are rendered as text/attributes, never as HTML. Images are loaded by URL under the CSP. mpv is controlled only through typed API commands; no shell strings are constructed from add-on data.

## 12. Dependency and supply chain

- `Cargo.lock` and `frontend/package-lock.json` are committed; CI uses `--locked` and `npm ci`.
- Dependabot monitors Cargo, npm (`/frontend`) and GitHub Actions.
- Network-facing dependencies: `reqwest` (rustls), `axum`, `tower-http`, `librqbit` (rustls), `sqlx` SQLite, `ring`, `url`.
- No GitHub Action runs privileged code on pull requests from forks beyond the standard read-only checkout; workflows use the default `GITHUB_TOKEN` with no write scopes.

## 13. Known gaps & residual risks (0.1.0)

1. **Partial encryption at rest** — see §7. DirectUrl provider header values are sealed with AES-256-GCM; add-on `config`, settings and non-header provider fields remain plaintext.
2. **Android shell is uncompiled source** — the `LaflixAndroid` bridge, if built later as written, uses `addJavascriptInterface` on a WebView loading local assets; the JNI/native core behind it does not exist yet. Do not distribute the Android scaffold as-is.
3. **Local API trusts local clients holding the token** — a local process that obtains the token has full API access (by design).
4. **mpv is external** — LAFLIX passes URLs and commands to the user's mpv build; a malicious mpv binary is outside LAFLIX's trust boundary.
5. **No content reputation** — the add-on registry verifies reachability, not safety or legality.
6. **Stream URL probing** — remote sources are not actively probed for reachability before being listed; they remain `unverified`.
7. **Standalone dev token on disk** — `<data>/dev-token` exists while `laflix-server` runs (mode 0600 on Unix; on Windows inherits directory ACLs). Do not run the standalone server on a shared account.
8. **Torrent metadata lookups reveal your IP** to DHT/trackers (inherent to BitTorrent).
9. **Third-party add-ons and stream hosts** are governed by their own security and privacy practices.

## 14. Hardening recommendations for users

- Keep your OS account and the LAFLIX data directory private to your user; apart from sealed DirectUrl provider headers, the database is plaintext.
- Leave **Allow local-network add-ons** off unless you actually run a LAN add-on; restart after changing it.
- Install mpv from a trusted source/package manager.
- Treat backup JSON exports as sensitive.
- Review installed add-ons' permissions; revoke resources or disable add-ons you no longer use.
- Do not expose the standalone API port to a network; it binds loopback only and is not designed for remote access.

## 15. Verification

Security-relevant unit tests live in `crates/laflix-security` (32 tests covering tokens, constant-time comparison, sealing, key files, URL policy, forbidden ranges, DNS policy, redirect rules, the guarded client, capped streaming, path confinement and filename sanitisation) and in `crates/laflix-torrent` (constant-time bridge tokens, 404/405/416 behaviour, range parsing, cleanup guards). See [`TESTING.md`](TESTING.md).
