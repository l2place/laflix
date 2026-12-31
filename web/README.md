# LAFLIX Web

Browser build of LAFLIX — live at [laflix.site](https://laflix.site) — wearing the same 0.10 design as the native desktop app: same palette
(`#141414` page, `#181818` surfaces, `#E50914` signal red), Archivo Black + Inter type,
folded-L mark, billboard hero and card system.

## Stack

- React 18 + TypeScript + Vite 6
- Tailwind CSS 3
- `hls.js` for HLS streams and native `<video>` for progressive MP4/WebM
- Stremio-compatible add-ons fetched directly from the browser (catalog, meta, stream, subtitles)
- `localStorage` profile: settings, add-ons, My List, favorites, resume points, history, recents

## Develop

```bash
cd web
npm install
npm run dev      # http://127.0.0.1:5173
npm run build    # typecheck + production bundle into web/dist
npm run preview  # serve web/dist on http://127.0.0.1:4173
```

## Features

- **Onboarding** — one-click Cinemeta install, browse add-ons, restore a JSON backup
- **Home** — rotating billboard, Continue Watching, catalog rows with arrows and skeletons
- **Discover** — equal-width catalog tabs across every enabled add-on, Load more
- **Categories** — type pills, Filters panel (Catalog / Genre-Year / Sort), Load more, Clear
- **Search** — expanding top-bar search + recent searches, debounced fan-out across catalogs, type chips
- **My List** — watchlist, favorites and history with resume progress
- **Add-ons** — install by manifest URL, enable/remove, 134-entry community browser with filters
- **Details** — glass modal, metadata, episodes by season, live source list (All / Playable / Torrent / External, sort)
- **Player** — HLS + MP4 playback, resume, auto-hiding controls, seek preview, volume, speed 0.25×–16×,
  subtitles from add-ons with SRT/VTT parsing and sync offset, stats mini-window, autoplay next episode
- **Settings** — skip intervals 1–60 s (typeable + slider), autoplay next, poster size, storage, export/import, reset

## Browser limits

- Torrent (`infoHash`) sources cannot join a swarm from a plain web page, so they are listed honestly as
  "Torrent · desktop" while direct HTTP/HLS sources play in the browser.
- Player playback depends on the stream host allowing browser requests (CORS for HLS manifests/segments
  and subtitles). A failed load shows the retry/back dialog with the reason.
- Speed tops out at 16× (browser `playbackRate` limit) instead of the native 100× FFmpeg pipeline.

## Deployment

GitHub Actions workflow `.github/workflows/pages.yml` builds `web/` and deploys `web/dist` to
GitHub Pages. `web/public/CNAME` carries `laflix.site`.

DNS (Namecheap, Advanced DNS):

| Type | Host | Value |
| --- | --- | --- |
| A | @ | 185.199.108.153 |
| A | @ | 185.199.109.153 |
| A | @ | 185.199.110.153 |
| A | @ | 185.199.111.153 |
| CNAME | www | l2place.github.io |

`web/scripts/postbuild.mjs` copies `index.html` to `404.html` so deep links survive a hard refresh on Pages.
