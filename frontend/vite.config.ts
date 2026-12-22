import { defineConfig, type Plugin } from 'vitest/config';
import react from '@vitejs/plugin-react';
import fs from 'node:fs';
import path from 'node:path';

/**
 * Dev-only bootstrap endpoint.
 *
 * The standalone local API (`laflix-server`, or `cargo run -p laflix-api --bin
 * laflix-server`) writes its listening port and a per-run bearer token to the
 * data directory. In `npm run dev` there is no Tauri shell to inject the
 * bootstrap object into `window`, so this middleware reads those two files
 * on demand. It is never part of a production build.
 */
function laflixDevBootstrap(): Plugin {
  const dataDir = process.env.LAFLIX_DATA_DIR || path.resolve(__dirname, '..', '.laflix-dev');
  return {
    name: 'laflix-dev-bootstrap',
    apply: 'serve',
    configureServer(server) {
      server.middlewares.use('/__laflix/bootstrap', (_req, res) => {
        try {
          const port = fs.readFileSync(path.join(dataDir, 'dev-port'), 'utf8').trim();
          const token = fs.readFileSync(path.join(dataDir, 'dev-token'), 'utf8').trim();
          if (!/^\d{2,5}$/.test(port) || token.length < 16) throw new Error('invalid dev bootstrap files');
          res.setHeader('Content-Type', 'application/json');
          res.setHeader('Cache-Control', 'no-store');
          res.end(JSON.stringify({ baseUrl: `http://127.0.0.1:${port}`, token }));
        } catch (err) {
          res.statusCode = 503;
          res.setHeader('Content-Type', 'application/json');
          res.end(
            JSON.stringify({
              error: {
                code: 'api_not_running',
                message:
                  'The local LAFLIX API is not running. Start it with `cargo run -p laflix-api --bin laflix-server` (from the repository root) and reload.',
                detail: String(err),
              },
            }),
          );
        }
      });
    },
  };
}

export default defineConfig({
  plugins: [react(), laflixDevBootstrap()],
  resolve: { alias: { '@': path.resolve(__dirname, 'src') } },
  server: { port: 5173, strictPort: true, host: '127.0.0.1' },
  preview: { port: 4173, strictPort: true, host: '127.0.0.1' },
  build: { target: 'es2022', sourcemap: false, chunkSizeWarningLimit: 900 },
  test: {
    environment: 'jsdom',
    globals: true,
    setupFiles: ['./src/test/setup.ts'],
    css: false,
  },
});
