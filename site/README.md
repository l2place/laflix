# LAFLIX — product website

Static landing site for the LAFLIX desktop app: what it is, screenshots, install routes and links to
GitHub. It does **not** stream media or store profiles — that's the native app's job (the older browser
player build is parked under `web/`).

## Design

Same visual language as the app: `#141414` page, `#181818` cards, `#E50914` signal red, Archivo Black
display type, Inter body, folded-L mark, dark gradients with red glow.

## Run

```bash
cd site
npm install
npm run dev      # http://127.0.0.1:5173
npm run build    # typecheck + production bundle into site/dist
npm run preview  # http://127.0.0.1:4180
```

## Deploy

`site/dist` is plain static files (`index.html`, hashed assets, fonts, screenshots, `404.html` copy of
the shell). Point any static host at it — GitHub Pages, Cloudflare Pages, Netlify, Vercel — and attach
`laflix.site` at that host. No env vars, no backend, no analytics.
