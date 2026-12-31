# Security Policy

## Supported versions

| Version | Supported |
| --- | --- |
| 0.10.x | Yes (current release) |
| 0.9.x | No |
| 0.8.x | No |
| < 0.8.0 | No |

LAFLIX is pre-1.0. Security fixes land on `main` and in the next 0.10.x patch release.

## Reporting a vulnerability

**Do not open a public issue, discussion or pull request for a vulnerability.**

Use GitHub's **private vulnerability reporting** for this repository:

**https://github.com/l2place/laflix/security/advisories/new**

That report stays private between you and the maintainer until a fix and advisory are published. If private reporting is unavailable to you, open a regular issue that only asks for a private channel — do not include exploit details in the issue.

Please include:

- a description of the issue and the component (crate, screen, add-on fetch path, player command, build script),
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

## Threat model & controls (0.10.0 desktop + web build)

LAFLIX 0.10.0 ships a pure-Rust native desktop process (eframe/egui + wgpu) and a static browser build at [laflix.site](https://laflix.site). Neither has a remote backend, bearer token or CORS API surface. While a torrent is streaming, the desktop app opens a loopback-only (`127.0.0.1`) HTTP range bridge for FFmpeg; the bridge serves only the selected torrent file, requires its per-session token and closes when playback stops or the source changes.

### In scope

| Threat | Control |
| --- | --- |
| Malicious add-on pointing requests at internal services (SSRF) | `laflix-security::HttpClient` accepts only `http`/`https`, resolves DNS before connecting, rejects loopback, RFC 1918, link-local, CGNAT, multicast, benchmarking, documentation, unspecified and reserved IPv4/IPv6 ranges (including IPv4-mapped IPv6), and pins the connection to the checked addresses. Redirects are followed manually (max 5), re-validated on every hop, and HTTPS→HTTP downgrades are refused. Proxy environment variables are ignored. Local-network targets require the explicit **Allow local-network add-ons** setting, read at startup. |
| Huge or hostile add-on/image responses exhausting memory | Every response is streamed under a hard cap: manifest 512 KiB, catalog/meta 4 MiB, streams 2 MiB, images 12 MiB. Advertised Content-Length is pre-checked and streamed bytes are counted. Arrays are clamped: catalogs 200, catalog items 200, videos 2 000, streams 200. |
| Subtitle track URLs | Subtitle tracks are fetched through `laflix-security` after `validate_stream_url`; files are capped at 4 MiB and only SRT/WebVTT text is parsed (no HTML/script execution). Auto sync runs FFmpeg with a fixed `silencedetect` argument vector and a 45 s timeout. |
| Stream URL tricks | Stream URLs from add-ons are validated with `validate_stream_url` before FFmpeg can launch: http/https only, no embedded credentials, no port 0, and public-address resolution unless local-network add-ons are enabled. Blocked sources stay visible with no Play action. |
| Add-on code execution | Add-ons are data-only. Only JSON is fetched and parsed; nothing from an add-on is executed. |
| Unbounded local state | SQLite queries are scoped to the local profile; UI lists and search/stream results are truncated; redirects, catalog items, videos and streams are capped. |
| Telemetry or hidden network calls | None. The app contacts only configured add-on hosts, image hosts referenced by their metadata, and stream URLs you choose to play. |
| Autoplay from untrusted launch flags | None; FFmpeg is spawned with fixed argument vectors, never a shell, and with `-nostdin`. |

### Known limitations

- **FFmpeg follow-up requests are not pinned or re-validated.** The start URL is checked once in `laflix-security`, but FFmpeg resolves it independently and may follow redirects or fetch HLS/DASH segment URLs that point at other hosts. Full egress control would require a local pinned proxy or OS firewall rules; treat add-ons you install as trusted software input.
- **Local data is plaintext.** The SQLite database (`laflix.db`) and cached images are stored unencrypted under the user profile; OS account permissions are the boundary. The current release stores no provider credentials or secrets.
- **Torrent streaming is desktop-only and upload-disabled.** The bundled `laflix-torrent` engine uses librqbit with `disable-upload`, reads only the selected media file and exposes it to FFmpeg through the loopback range bridge. The web build cannot join a torrent swarm and marks `infoHash` sources as desktop-only. Torrent metadata and peers are untrusted network input like any stream host.
- **Add-on registry is not a reputation system.** Curated entries are fetched live, but installing a custom add-on is your choice; its metadata and stream URLs are untrusted input.
- **Dependencies and OS.** Third-party add-ons, stream hosts, FFmpeg itself, graphics/audio drivers and the operating system are out of scope.

### Trust boundaries

- **Trusted:** the local user, the LAFLIX binary, the user's FFmpeg installation, the local data directory.
- **Untrusted:** every add-on response (manifest, catalog, meta, streams), every remote stream URL and redirect target, every image URL from metadata, the FFmpeg process output received by the player.

### Out of scope

- Vulnerabilities that require an already-compromised local account or physical access to an unlocked machine.
- Malicious add-ons being installed by the user and serving bad metadata or stream links (the app treats them as data only; the registry does not judge content).
- Denial of service against your own machine through settings you control.
- Content legality or licensing of sources the user configures.

## Safe harbour

We will not pursue action against researchers who act in good faith, avoid privacy violations and service disruption, and give us reasonable time to fix the issue before disclosure. Do not test against third-party services or systems you do not own or have permission to test.
