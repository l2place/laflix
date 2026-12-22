// End-to-end playback flow check (requires backend + Vite dev server running).
// Usage: node scripts/e2e-flow.mjs [baseUrl]
import { chromium } from 'playwright-core';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';

const baseUrl = process.argv[2] || 'http://127.0.0.1:5173';
const repoRoot = path.resolve(process.cwd(), '..');
const devDir = process.env.LAFLIX_DEV_DIR || path.join(repoRoot, '.laflix-dev');
const outDir = path.join(process.cwd(), '.ui-audit');
fs.mkdirSync(outDir, { recursive: true });

const port = fs.readFileSync(path.join(devDir, 'dev-port'), 'utf8').trim();
const token = fs.readFileSync(path.join(devDir, 'dev-token'), 'utf8').trim();
const apiBase = `http://127.0.0.1:${port}`;
async function api(p, options = {}) {
  const res = await fetch(`${apiBase}${p}`, {
    ...options,
    headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json', ...(options.headers || {}) },
  });
  if (!res.ok) throw new Error(`${p} -> ${res.status} ${await res.text()}`);
  return res.json();
}

function findChrome() {
  if (process.env.CHROME_PATH && fs.existsSync(process.env.CHROME_PATH)) return process.env.CHROME_PATH;
  const local = process.env.LOCALAPPDATA || path.join(os.homedir(), 'AppData', 'Local');
  const dir = path.join(local, 'ms-playwright');
  if (!fs.existsSync(dir)) return undefined;
  for (const d of fs.readdirSync(dir).filter((x) => x.startsWith('chromium-')).sort().reverse()) {
    for (const rel of ['chrome-win64/chrome.exe', 'chrome-win/chrome.exe', 'chrome-linux/chrome']) {
      const c = path.join(dir, d, rel);
      if (fs.existsSync(c)) return c;
    }
  }
  return undefined;
}

const browser = await chromium.launch({ executablePath: findChrome(), headless: true, args: ['--disable-gpu', '--no-sandbox'] });
const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, colorScheme: 'dark' });
const page = await context.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(`pageerror: ${e}`));
page.on('console', (m) => {
  if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(`console: ${m.text()}`);
});

let failed = 0;
let originalSettings = null;
function check(name, cond, detail = '') {
  if (cond) console.log(`  PASS  ${name}${detail ? ` — ${detail}` : ''}`);
  else {
    console.log(`  FAIL  ${name}${detail ? ` — ${detail}` : ''}`);
    failed++;
  }
}

try {
  // The legacy flow exercises the mpv engine; embedded playback has its own
  // script (e2e-webplayer.mjs). Force mpv for this run and restore afterwards.
  originalSettings = await api('/api/settings');
  await api('/api/settings', {
    method: 'PUT',
    body: JSON.stringify({ ...originalSettings, playback: { ...originalSettings.playback, playerEngine: 'mpv' } }),
  });

  // Ensure a playback session is not lingering from a previous run, and seed a
  // resume point so the resume assertions are deterministic on a fresh profile.
  await api('/api/player/command', { method: 'POST', body: JSON.stringify({ action: 'stop' }) }).catch(() => {});
  await api('/api/webplayer/command', { method: 'POST', body: JSON.stringify({ action: 'stop' }) }).catch(() => {});
  const seeded = await api('/api/progress/movie/tt0816692').catch(() => ({ progress: null }));
  if (!seeded?.progress || seeded.progress.completed || seeded.progress.positionSeconds < 30) {
    await api('/api/progress', {
      method: 'PUT',
      body: JSON.stringify({
        mediaId: 'tt0816692',
        type: 'movie',
        title: 'Interstellar',
        poster: 'https://images.metahub.space/poster/medium/tt0816692/img',
        year: '2014',
        positionSeconds: 60,
        durationSeconds: 6000,
        completed: false,
      }),
    });
  }

  console.log('\n1) Details page → Play → SourcePicker');
  await page.goto(`${baseUrl}/details/movie/tt0816692`, { waitUntil: 'domcontentloaded' });
  await page.getByRole('link', { name: /^Play$/ }).or(page.getByRole('button', { name: /^Play$/ })).first().waitFor({ timeout: 30000 });
  await page.waitForTimeout(600);
  await page.screenshot({ path: path.join(outDir, 'e2e-01-details.png') });
  await page.getByRole('link', { name: /^Play$/ }).or(page.getByRole('button', { name: /^Play$/ })).first().click();
  // Source picker modal appears (auto-start may begin immediately).
  await page.getByRole('dialog').waitFor({ timeout: 15000 });
  const dialogTextEarly = await page.getByRole('dialog').innerText();
  console.log('  dialog:', dialogTextEarly.replace(/\s+/g, ' ').slice(0, 180));
  await page.screenshot({ path: path.join(outDir, 'e2e-02-source-picker.png') });

  // Wait for navigation to the player page (auto-start with supported source).
  await page.waitForURL('**/player', { timeout: 60000 });
  console.log('  navigated to', page.url());
  let state = await api('/api/player');
  for (let i = 0; i < 30; i += 1) {
    if (state.session && ['playing', 'paused'].includes(state.status)) break;
    await page.waitForTimeout(400);
    state = await api('/api/player');
  }
  await page.waitForTimeout(1200);
  await page.screenshot({ path: path.join(outDir, 'e2e-03-player-initial.png') });
  state = await api('/api/player');
  check('player has an active session', Boolean(state.session), state.session?.sourceTitle || '');
  check('mpv engine reported available', state.engineAvailable === true, state.engineVersion || '');
  check('session media is Interstellar', state.session?.mediaId === 'tt0816692');
  check('status playing (or paused waiting user)', ['playing', 'paused'].includes(state.status), `status=${state.status}`);
  check('resumed from saved position', typeof state.session?.resumedFrom === 'number' && state.session.resumedFrom > 0, `resumedFrom=${state.session?.resumedFrom?.toFixed?.(1)}`);

  console.log('\n2) Player controls');
  await page.mouse.move(720, 450);
  await page.waitForTimeout(400);
  const pauseButton = page.getByRole('button', { name: /^Pause$/ });
  await pauseButton.waitFor({ timeout: 8000 });
  await page.screenshot({ path: path.join(outDir, 'e2e-04-player-controls.png') });
  await pauseButton.click();
  await page.waitForTimeout(1200);
  state = await api('/api/player');
  check('pause command stops playback', state.paused === true && state.status === 'paused', `status=${state.status}`);
  await page.screenshot({ path: path.join(outDir, 'e2e-05-player-paused.png') });

  const posBefore = state.positionSeconds;
  await page.getByRole('button', { name: /^Play$/ }).first().click();
  await page.waitForTimeout(1500);
  state = await api('/api/player');
  check('resume after pause advances position', state.positionSeconds > posBefore, `${posBefore.toFixed(1)} → ${state.positionSeconds.toFixed(1)}`);

  // Keyboard seek forward 30s (Shift+ArrowRight)
  await page.keyboard.press('Shift+ArrowRight');
  await page.waitForTimeout(1800);
  const afterSeek = await api('/api/player');
  check('Shift+ArrowRight seeks forward ~30s', afterSeek.positionSeconds > state.positionSeconds + 15, `${state.positionSeconds.toFixed(1)} → ${afterSeek.positionSeconds.toFixed(1)}`);

  // Volume down via ArrowDown (visible controls / window listener)
  await page.keyboard.press('ArrowDown');
  await page.waitForTimeout(500);
  const afterVol = await api('/api/player');
  check('ArrowDown lowers volume', afterVol.volume < state.volume, `${state.volume} → ${afterVol.volume}`);

  // Stats panel
  await page.mouse.move(700, 500);
  await page.waitForTimeout(300);
  await page.getByRole('button', { name: /Playback stats/ }).first().click();
  await page.waitForTimeout(600);
  await page.screenshot({ path: path.join(outDir, 'e2e-06-player-stats.png') });
  const statsText = await page.locator('body').innerText();
  check('stats panel opens with real engine data', /Dropped frames/.test(statsText) && /Engine/.test(statsText));
  await page.keyboard.press('Escape');
  await page.waitForTimeout(300);

  console.log('\n3) Stop playback → progress + history persisted');
  const beforeStop = await api('/api/player');
  // Back button stops playback and navigates back.
  await page.mouse.move(700, 500);
  await page.waitForTimeout(300);
  await page.getByRole('button', { name: /Stop playback and go back/ }).click().catch(async () => {
    await page.keyboard.press('Escape');
  });
  await page.waitForTimeout(2500);
  state = await api('/api/player');
  check('player stopped after leaving', state.session === null || state.status === 'idle', `status=${state.status}`);
  const prog = await api('/api/progress/movie/tt0816692');
  check('progress persisted (>30s in)', Boolean(prog.progress) && prog.progress.positionSeconds >= 30, `pos=${prog.progress?.positionSeconds?.toFixed?.(1)} completed=${prog.progress?.completed}`);
  const history = await api('/api/history?limit=5');
  check('watch history entry recorded', history.some((h) => h.mediaId === 'tt0816692'), `${history.length} entr${history.length === 1 ? 'y' : 'ies'}`);

  console.log('\n4) Home Continue Watching + Library');
  await page.goto(`${baseUrl}/`, { waitUntil: 'domcontentloaded' });
  await page.waitForTimeout(2500);
  const homeText = await page.locator('body').innerText();
  check('home shows Continue Watching row', /Continue Watching/.test(homeText));
  await page.screenshot({ path: path.join(outDir, 'e2e-07-home-continue.png') });
  await page.goto(`${baseUrl}/library?tab=watching`, { waitUntil: 'domcontentloaded' });
  await page.waitForTimeout(2000);
  await page.screenshot({ path: path.join(outDir, 'e2e-08-library-watching.png') });
  const libText = await page.locator('body').innerText();
  check('library Watching tab lists Interstellar', /Interstellar/.test(libText));

  console.log('\n5) Watchlist + favorite toggles');
  await page.goto(`${baseUrl}/details/movie/tt0816692`, { waitUntil: 'domcontentloaded' });
  await page.waitForTimeout(1500);
  const wlButton = page.getByRole('button', { name: /Add to watchlist/i }).first();
  if (await wlButton.count()) {
    await wlButton.click();
    await page.waitForTimeout(1200);
  }
  const wl = await api('/api/library?tab=watchlist');
  check('watchlist contains Interstellar', wl.items.some((i) => i.id === 'tt0816692'), `${wl.items.length} item(s)`);

  check('no uncaught page errors during flow', errors.length === 0, errors.slice(0, 3).join(' | '));
} catch (err) {
  console.error('\nE2E FLOW ERROR:', err);
  try {
    await page.screenshot({ path: path.join(outDir, 'e2e-failure.png') });
  } catch {}
  failed++;
} finally {
  await browser.close();
  if (originalSettings) {
    await api('/api/settings', { method: 'PUT', body: JSON.stringify(originalSettings) }).catch(() => {});
  }
}

console.log(failed === 0 ? '\nE2E FLOW: ALL CHECKS PASSED' : `\nE2E FLOW: ${failed} CHECK(S) FAILED`);
process.exit(failed === 0 ? 0 : 1);
