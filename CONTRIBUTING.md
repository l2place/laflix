# Contributing to LAFLIX

Thanks for wanting to help. LAFLIX is a local-first, pure Rust native streaming shell; it stays useful by staying honest, small and verifiable. Read this file and [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) before opening a large change.

## Development setup

Requirements:

- Rust stable (workspace tested on 1.101) with `rustfmt` and `clippy`.
- FFmpeg + FFprobe at runtime for playback (optional for unit tests). Put them on `PATH` or point `LAFLIX_FFMPEG_PATH` / `LAFLIX_FFPROBE_PATH` at them.
- No Node.js, npm or web toolchain is needed.

```bash
cargo run -p laflix-app          # launch the native app
cargo build --release -p laflix-app
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

The first launch creates the data directory and shows onboarding. Click **Install Cinemeta** for catalog and metadata data.

## Repository layout

| Path | Contents |
| --- | --- |
| `crates/laflix-core` | Shared models, `AppPaths`, settings, `LaflixError` |
| `crates/laflix-security` | SSRF-guarded HTTP client, stream URL validation, capped bodies |
| `crates/laflix-database` | SQLite via SQLx: add-ons, settings, library, progress, history |
| `crates/laflix-addons` | Stremio manifest/catalog/meta/stream client, curated registry |
| `crates/laflix-player` | Native FFmpeg video/audio decode and cpal output |
| `crates/laflix-app` | eframe/egui native interface, state, views, bundled fonts and icon |
| `migrations/` | SQLite schema (`0001_init.sql`) |
| `docs/assets/` | Logo lockup and screenshots (home, playback, settings) |

There are no legacy web shells in the tree: the app is the single `laflix-app` binary plus the support crates listed above.

## Coding standards

### Rust

- Rust 2021, workspace dependencies from the root `Cargo.toml`. Do not add dependencies casually; justify new ones in the PR.
- Domain errors are `laflix_core::LaflixError`; map foreign errors into the closest variant. Do not `unwrap()` in app code on network, database or user input.
- All add-on HTTP goes through `laflix_security::HttpClient` with a hard response cap. Never construct an unguarded client for add-on fetches.
- Validate stream URLs with `laflix_security::validate_stream_url` before passing them to FFmpeg.
- Bound every loop over outside data (redirects, catalogs, videos, streams, image fetches, search results). Fail closed on malformed input.
- Keep network/state work in Tokio tasks; communicate with the UI over `AppMsg` and call `request_repaint`. The UI thread must not block on HTTP.
- Comments explain *why* (constraints, invariants, failure modes), not *what*.
- Tests live beside the code. Network-dependent live tests are marked `#[ignore]` and run explicitly; deterministic protocol tests use a loopback mock server with the local opt-in enabled.

### UI

- Native egui only: no webview, no JS, no embedded browser.
- Palette and typography come from `crates/laflix-app/src/theme.rs` (`PAGE`, `SURFACE`, `SURFACE_3`, `ACCENT`, `TEXT`, `MUTED`, `GREEN`, `ERROR`, Archivo Black headings, Inter body). Prefer existing theme helpers, vector icons and gradient meshes over ad-hoc styling.
- Keep one concern per view function; collect actions during rendering and apply them after the borrow ends rather than mutating state inside closures.
- Show honest errors and empty states; never present placeholder or blocked sources as playable.

### Cross-cutting

- **No bundled content, no telemetry, no torrent uploads.** These are product invariants.
- **Do not overclaim.** README and changelog must separate implemented features, tested behaviour and known limitations.
- Every untrusted external payload is data only. Never execute add-on content.

## Tests and checks

Before opening a PR:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Opt-in tests:

```bash
cargo test -p laflix-addons -- --ignored live_cinemeta --nocapture
$env:LAFLIX_FFMPEG_PATH = "C:\path\to\ffmpeg.exe"
cargo test -p laflix-player -- --ignored --nocapture
```

If a check cannot run on your machine (for example FFmpeg playback without an audio device), say so in the PR.

## Commit and PR process

1. **Open an issue first** for anything larger than a bug fix or small improvement — especially protocol changes, new dependencies, schema changes or new screens.
2. **Branch** from `main`: `feat/…`, `fix/…`, `docs/…`, `chore/…`.
3. **Commit messages** follow Conventional Commits (`feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`). Keep each commit buildable.
4. **One concern per PR.** Include what changed and why, how it was tested, screenshots for UI changes, and any new limitations.
5. **Schema changes** update `migrations/` and `crates/laflix-database` in the same PR.
6. If you change a shipped feature, update `README.md` and `CHANGELOG.md` in the same PR.

## Scope notes

- **Out of scope:** bundling or linking to copyrighted media, scraping paywalled services, adding torrent upload/seeding, adding telemetry or remote config, bypassing DRM, and anything that makes LAFLIX depend on a central service operated by the project.
- **In scope:** Stremio protocol compatibility, native player improvements, subtitle support, torrent streaming engine, provider adapters, accessibility/TV navigation, performance and test coverage.
- The curated registry should only list entries whose manifests are fetched and validated live.
- The single hard content rule is no sexual content involving minors.

## Security

Do not open public issues for vulnerabilities. Follow [`SECURITY.md`](SECURITY.md).
