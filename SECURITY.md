# Security Policy

## Supported versions

| Version | Supported |
| --- | --- |
| 0.1.x | Yes (current release) |
| < 0.1.0 | No |

LAFLIX is pre-1.0. Security fixes land on `main` and in the next 0.1.x patch release.

## Reporting a vulnerability

**Do not open a public issue, discussion or pull request for a vulnerability.**

Use GitHub's **private vulnerability reporting** for this repository:

**https://github.com/l2place/laflix/security/advisories/new**

That report stays private between you and the maintainer until a fix and advisory are published. If private reporting is unavailable to you, open a regular issue that only asks for a private channel — do not include exploit details in the issue.

Please include:

- a description of the issue and the component (crate, route, frontend page, build script),
- reproduction steps or a proof-of-concept,
- affected version or commit,
- the impact you believe it has,
- any suggested fix.

Do not include real third-party secrets, personal data or malicious payloads beyond what is needed to demonstrate the issue.

### What to expect

- Acknowledgement of the report, typically within a few days.
- An assessment of severity and scope.
- Coordinated disclosure: we will agree on a timeline with you before any public write-up. Credit is given unless you prefer otherwise.
- Please give us a reasonable window to ship a fix before publishing details.

## Threat model & controls

LAFLIX runs as a local desktop application. It is not a multi-user server and does not expose a network listener beyond loopback. The controls below are implemented in the current codebase; see [`docs/SECURITY.md`](docs/SECURITY.md) for the detailed model and exact constants.

### In scope

| Threat | Control |
| --- | --- |
| Other local processes or browser pages reaching the API | API binds `127.0.0.1` only; every route except `GET /api/health` requires `Authorization: Bearer <token>` with a per-run token (64 hex chars from `ring::SystemRandom`), compared in constant time. CORS restricts browser origins to Vite dev/preview and Tauri origins. Token files written by the standalone dev server are `0600` on Unix. |
| Malicious add-on redirecting requests to internal services (SSRF) | URL validation requires http/https, rejects embedded credentials and port 0, and blocks loopback, RFC 1918, link-local, CGNAT, multicast, reserved and IPv6 local ranges — including after DNS resolution. Redirects are re-validated per hop (max 5) and HTTPS→HTTP downgrades are rejected. Local-network targets require the explicit **Allow local-network add-ons** setting (read at startup). |
| Huge or hostile add-on responses exhausting memory | Every response is read through a hard byte cap: manifest 512 KiB, catalog/meta/streams 16 MiB, subtitles 4 MiB, addon_catalog 2 MiB, subtitle download 4–8 MiB. Array lengths are clamped (catalogs 500 items/page, 5000 videos, 200 streams, 2000 subtitle refs, 60 registry entries). |
| Add-on code execution | Add-ons are data-only: only JSON is fetched, parsed defensively and normalized. Nothing from an add-on is executed. |
| Path traversal or dangerous file names | `ensure_within_root` rejects absolute paths, `..`, and symlink escapes; `sanitize_filename` strips separators/control/reserved characters and neutralises Windows device names. |
| Torrent upload/privacy leaks | Uploads are disabled at compile time (`librqbit` feature `disable-upload`) and in session options; the settings validator forces the upload cap to 0. DHT is enabled for metadata/peer discovery; no UPnP/NAT-PMP is configured. |
| Torrent stream URL guessing | The localhost range bridge serves only `GET`/`HEAD` on `/stream/{id}/{token}` with a random 128-bit per-torrent token compared in constant time. |
| Secrets at rest | DirectUrl provider HTTP header values are sealed with AES-256-GCM (`ring::aead`, random nonces) before SQLite persistence using a 32-byte key file created on first start (`<data>/secret.key`, `0600` on Unix). Values are decrypted only for the authenticated local API, provider validation, stream resolution and mpv header forwarding. Add-on `config`, settings and non-header provider fields are still plain JSON — keep the data directory private with OS file permissions and do not store unrelated credentials there. |
| Malicious stream targets | Playback URLs are validated before being handed to mpv. Direct/local source probing is conservative: remote sources are never labelled "available" without evidence, and external targets are never recommended. |
| Dependency and release integrity | CI runs tests on Linux, macOS and Windows with a committed `Cargo.lock`; Dependabot watches Cargo, npm and GitHub Actions. |

### Trust boundaries

- **Trusted:** the local user, the installed LAFLIX binaries, the user's mpv installation, the local data directory.
- **Untrusted:** every add-on response (manifest, catalog, meta, streams, subtitles, addon_catalog), every remote stream URL, torrent metadata, subtitle files, backup files imported by the user.

### Out of scope

- Vulnerabilities that require an already-compromised local account or physical access to an unlocked machine.
- Malicious add-ons being *installed* by the user and then serving bad metadata or bad stream links (the sandbox makes them data-only; it cannot judge their content). The registry only verifies that a manifest is reachable; it is not a curation or reputation system.
- Denial of service against your own machine through settings you control (e.g. a very large Local Library folder or unlimited torrent download).
- The security of third-party add-ons, stream hosts, trackers, mpv itself, or the operating system.
- Content legality or licensing of sources the user configures.
- Torrent upload/seeding: not implemented by design.
- The Android TV shell under `apps/android/` until it is compiled and shipped; it is currently a source scaffold.

## Safe harbour

We will not pursue action against researchers who act in good faith, avoid privacy violations and service disruption, and give us reasonable time to fix the issue before disclosure. Do not test against third-party services or systems you do not own or have permission to test.
