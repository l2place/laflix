# Contributing to LAFLIX

Thanks for wanting to help. LAFLIX is a local-first Rust + React streaming shell, and it stays useful by staying honest, small and verifiable. Read this file, [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) and [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) before opening a large change.

## Development setup

Requirements: Rust stable 1.80+ (tested on 1.100.1), Node 20+ and npm. mpv is optional for building and tests, required for real playback.

```bash
# quick path
./scripts/setup.ps1      # Windows PowerShell
./scripts/setup.sh       # Linux / macOS

# or manually
npm --prefix frontend install
```

See [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) for per-OS details, running the standalone API with Vite, running the Tauri shell, data directories and logging.

## Repository layout

| Path | Contents |
| --- | --- |
| `crates/laflix-core` | Shared models, `AppPaths`, settings, errors |
| `crates/laflix-security` | Tokens, SSRF/URL policy, capped HTTP client, sealing, path confinement |
| `crates/laflix-database` | SQLite via SQLx, migrations, library, cache, backup |
| `crates/laflix-addons` | Stremio manifest/resource client, normalization, manager, registry |
| `crates/laflix-metadata` | Catalog, meta, search and discover engine with caching |
| `crates/laflix-subtitles` | SRT / WebVTT / ASS / SSA parsing and WebVTT conversion |
| `crates/laflix-providers` | Add-on streams, Direct URL and Local Library providers |
| `crates/laflix-resolver` | Dedupe, compatibility, scoring, recommendation |
| `crates/laflix-torrent` | librqbit session and localhost range bridge |
| `crates/laflix-player` | mpv discovery and JSON IPC engine |
| `crates/laflix-api` | Local Axum API, player controller, `laflix-server` binary |
| `apps/desktop/src-tauri` | Tauri 2 shell (`laflix-desktop`, binary `laflix`) |
| `apps/android` | Android TV shell scaffold (source only) |
| `frontend/` | React + TypeScript UI |
| `docs/` | Architecture, API, playbooks, status |
| `scripts/` | Setup, dev, build, test and audit scripts |

## Coding standards

### Rust

- Rust 2021, workspace lints and dependencies from the root `Cargo.toml`. Do not add dependencies casually; justify new ones in the PR.
- Errors are `laflix_core::LaflixError`; map foreign errors into the closest variant. Never `unwrap()` on network, database or user input.
- All external HTTP goes through `laflix-security` (`build_http_client`, `fetch_limited_bytes`, `validate_url_resolved`) with a hard response cap. Never construct an unguarded client.
- Bound every loop over outside data (file scans, JSON lists, redirects, search results). Fail closed on malformed input.
- Comments explain *why* (constraints, invariants, failure modes), not *what*.
- Tests live beside the code or in `crate/tests/`; network-dependent tests use loopback mock servers, never the public internet.

### TypeScript / React

- Strict TypeScript. API shapes live in `frontend/src/types/api.ts` and mirror the camelCase Serde output of `laflix-core`.
- All API calls go through `frontend/src/lib/api.ts` (`apiRequest` handles bootstrap, bearer token, timeouts and `{ error: { code, message, status } }` parsing).
- TanStack Query for server state, Zustand for UI state. Keep components accessible: labelled controls, focus states, keyboard operation, TV spatial navigation compatibility (`data-focusable`, modals with `data-modal-open`).
- Tailwind utility classes with the existing tokens (`ink`, `brand`, `copy-*`); no new CSS framework.

### Cross-cutting

- **No bundled content, no telemetry, no torrent uploads.** These are product invariants, not preferences.
- **Do not overclaim.** Docs, UI copy and status tables must distinguish "verified live", "unit tested" and "not verified".
- Every untrusted external payload is data only. Never execute add-on content.

## Tests and checks

Run these before opening a PR (matching CI):

```bash
npm --prefix frontend run typecheck
npm --prefix frontend test
npm --prefix frontend run build
cargo test --workspace --exclude laflix-desktop --locked
cargo check -p laflix-desktop      # requires frontend/dist from the build step above
```

Formatting: `cargo fmt --all -- --check` for Rust where practical; keep edits in touched files consistent with surrounding formatting. See [`docs/TESTING.md`](docs/TESTING.md) for the Playwright audit scripts (`frontend/scripts/ui-audit.mjs`, `frontend/scripts/e2e-flow.mjs`).

## Commit and PR process

1. **Open an issue first** for anything larger than a bug fix or small improvement — especially new providers, add-on protocol changes, API routes or schema changes.
2. **Branch** from `main`: `feat/…`, `fix/…`, `docs/…`, `chore/…`.
3. **Commit messages** follow Conventional Commits (`feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`). Keep each commit buildable.
4. **One concern per PR.** Include: what changed and why, how it was tested, screenshots for UI changes, and any new limitations. Use the PR template.
5. **Schema or API contract changes** must update `migrations/`, `crates/laflix-core`, `frontend/src/types/api.ts`, `docs/API.md` and `docs/INTERNAL_CONTRACTS.md` in the same PR.
6. **Rust and frontend checks must pass.** If a check cannot run on your machine (for example the Tauri build without system WebKit libraries), say so in the PR.
7. **CI** runs frontend typecheck/tests/build, Rust tests on Linux/macOS/Windows, and a desktop `cargo check` on Linux.

## Scope notes

- **Out of scope:** bundling or linking to copyrighted media, scraping paywalled services, adding torrent upload/seeding, adding telemetry or remote config, bypassing DRM, and anything that makes LAFLIX depend on a central service operated by the project.
- **In scope:** protocol compatibility improvements, new provider adapters, subtitle handling, accessibility/TV improvements, performance and test coverage.
- The add-on store registry only lists entries whose manifests were fetched live. Do not hard-code unverified listings.
- The single hard content rule is no sexual content involving minors.

## Security

Do not open public issues for vulnerabilities. Follow [`SECURITY.md`](SECURITY.md).
