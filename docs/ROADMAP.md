# LAFLIX Roadmap

A short, honest list of what comes next. Nothing here is promised for a specific release date; items are ordered roughly by impact. See [`IMPLEMENTATION_STATUS.md`](IMPLEMENTATION_STATUS.md) for what already exists.

## Near term

- **Android TV core embedding (JNI)** — build the Rust core as a `cdylib` for Android ABIs, implement `LaflixCoreNative.nativeStart/nativeStop`, return the bootstrap JSON to the WebView bridge, and add a direct-stream playback mode so the mobile API does not depend on an mpv process.
- **Android playback option** — integrate **Media3 / ExoPlayer** (or an embedded libmpv) in the Android shell; choose one and document the format coverage honestly.
- **Extend secrets sealing to add-on config** — DirectUrl provider `headers[].value` entries are already sealed with AES-256-GCM (`laflix-api/src/secrets.rs`); apply the same envelope to add-on `config` values and other credential-like fields, with a migration path for existing rows.
- **Provider headers in embedded playback** — sealed DirectUrl headers are forwarded to mpv; extend them to the embedded path (FFmpeg `-headers` plus a local proxy option for direct `<video>` streams) and keep the sealed-at-rest guarantee.
- **`.torrent` file support** — fetch and parse `.torrent` URLs (bounded size, validated bencode) and hand bytes to librqbit instead of rejecting them.
- **Multi-profile UI** — the schema is already profile-scoped; add profile management, switching and per-profile backup.

## Mid term

- **Embedded player refinements** — on-demand segment generation so long-distance seeks are instant without restarting FFmpeg, embedded (in-container) subtitle extraction, chapter markers and subtitle styling options.
- **More provider adapters** — additional user-configured provider kinds (e.g. WebDAV, Jellyfin/Emby-compatible servers) behind the existing `StreamProvider` trait, each with config validation and tests.
- **i18n** — extract UI strings, ship a first set of locales, and forward the language tag to metadata requests (or remove the dead setting hint).
- **Automatic subtitle improvements** — preferred/forced track selection, multiple preferred languages, and on-demand subtitle search from the player (live auto-pickup for one preferred language is implemented and verified).
- **Torrent engine polish** — expose the listen port properly, expose file selection in the source picker, surface piece availability, optional sequential tuning, and live-swarm integration tests.
- **Player experience** — richer diagnostics, per-title audio/subtitle memory, and TV-remote media keys for the embedded player.

## Longer term

- **Plugin registry** — a signed/verified community index with manifest review guidelines beyond live reachability checks.
- **Library metadata refresh** — background refresh of stale cards, smarter matching for Local Library (NFO parsing, folder-per-title heuristics).
- **Optional encrypted local database** — SQLCipher or field-level encryption for the whole SQLite store.
- **Desktop packaging pipeline** — signed Windows/macOS/Linux installers published from CI with checksums and release notes.
- **Accessibility audit** — screen-reader pass, colour-contrast verification, reduced-motion coverage for every animation.

## Non-goals

These will not be added:

- Bundled or hosted media content, or default stream sources.
- Torrent uploading/seeding.
- Telemetry, accounts, or any project-operated central service.
- DRM circumvention or scraping paywalled services.
- Anything involving sexual content involving minors.
