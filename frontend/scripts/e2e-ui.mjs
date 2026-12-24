// Interactive UI checks: add-on registry install/remove, settings persistence,
// collections create/delete, search typing. Requires backend + Vite dev server.
// Usage: node scripts/e2e-ui.mjs [baseUrl]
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
const context = await browser.newContext({ viewport: { width: 1440, height: 950 }, colorScheme: 'dark' });
const page = await context.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(`pageerror: ${e}`));
page.on('console', (m) => {
  if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(`console: ${m.text()}`);
});

let failed = 0;
function check(name, cond, detail = '') {
  if (cond) console.log(`  PASS  ${name}${detail ? ` — ${detail}` : ''}`);
  else {
    console.log(`  FAIL  ${name}${detail ? ` — ${detail}` : ''}`);
    failed++;
  }
}

try {
  console.log('\n1) Add-on Store: browse registry, search, install, remove');
  const before = await api('/api/addons');
  await page.goto(`${baseUrl}/addons?tab=browse`, { waitUntil: 'domcontentloaded' });
  await page.waitForSelector('article', { timeout: 30000 });
  await page.waitForTimeout(800);
  const cardCount = await page.locator('article').count();
  check('registry renders verified add-on cards', cardCount >= 20, `${cardCount} cards`);
  await page.screenshot({ path: path.join(outDir, 'ui-01-addons-browse.png') });

  const search = page.getByPlaceholder('Search add-ons by name or description');
  await search.fill('YouTube');
  await page.waitForTimeout(700);
  const youtubeCard = page.locator('article').filter({ has: page.getByRole('heading', { name: 'YouTube', exact: true }) }).first();
  await youtubeCard.waitFor({ timeout: 8000 });
  await page.screenshot({ path: path.join(outDir, 'ui-02-addons-search.png') });
  const youtubeAlreadyInstalled = before.some((a) => a.name === 'YouTube');
  if (!youtubeAlreadyInstalled) {
    await youtubeCard.getByRole('button', { name: /^Install$/ }).click();
    await page.waitForFunction(
      async ({ base, tok }) => {
        const r = await fetch(`${base}/api/addons`, { headers: { Authorization: `Bearer ${tok}` } });
        const list = await r.json();
        return list.length > 4;
      },
      { base: apiBase, tok: token },
      { timeout: 30000 },
    );
    const afterInstall = await api('/api/addons');
    const yt = afterInstall.find((a) => a.name === 'YouTube');
    check('installing from registry adds the add-on via live manifest', Boolean(yt), yt ? `${yt.id} v${yt.version}` : '');
    await page.waitForTimeout(800);
    await page.screenshot({ path: path.join(outDir, 'ui-03-addons-installed-from-registry.png') });

    // Remove it from the Installed tab via the confirmation flow.
    await page.goto(`${baseUrl}/addons`, { waitUntil: 'domcontentloaded' });
    await page.waitForSelector('article', { timeout: 15000 });
    const installedCard = page.locator('article').filter({ has: page.getByRole('heading', { name: 'YouTube', exact: true }) }).first();
    await installedCard.waitFor({ timeout: 10000 });
    await installedCard.getByRole('button', { name: /^Remove$/ }).click();
    const dialog = page.getByRole('dialog');
    await dialog.waitFor({ timeout: 5000 });
    await dialog.getByRole('button', { name: /^Remove$/ }).click();
    await page.waitForFunction(
      async ({ base, tok }) => {
        const r = await fetch(`${base}/api/addons`, { headers: { Authorization: `Bearer ${tok}` } });
        const list = await r.json();
        return !list.some((a) => a.name === 'YouTube');
      },
      { base: apiBase, tok: token },
      { timeout: 30000 },
    );
    const afterRemove = await api('/api/addons');
    check('removing via confirmation modal removes the add-on', !afterRemove.some((a) => a.name === 'YouTube'), `${afterRemove.length} add-ons remain`);
  } else {
    check('YouTube install/remove skipped (already installed)', true);
  }

  console.log('\n2) Settings: toggle, save, persistence');
  await page.goto(`${baseUrl}/settings?section=general`, { waitUntil: 'domcontentloaded' });
  await page.waitForSelector('main', { timeout: 15000 });
  await page.waitForTimeout(800);
  const settingsBefore = await api('/api/settings');
  const resumeSwitch = page.getByRole('switch', { name: /Resume last session/i });
  await resumeSwitch.waitFor({ timeout: 8000 });
  await resumeSwitch.click();
  await page.getByRole('button', { name: 'Save changes' }).waitFor({ timeout: 5000 });
  await page.screenshot({ path: path.join(outDir, 'ui-04-settings-dirty.png') });
  await page.getByRole('button', { name: 'Save changes' }).click();
  await page.waitForFunction(
    async ({ base, tok }) => {
      const r = await fetch(`${base}/api/settings`, { headers: { Authorization: `Bearer ${tok}` } });
      const s = await r.json();
      return s.general.resumeLastSession === true;
    },
    { base: apiBase, tok: token },
    { timeout: 15000 },
  );
  const settingsAfter = await api('/api/settings');
  check('saving settings persists to SQLite', settingsAfter.general.resumeLastSession === true, `was ${settingsBefore.general.resumeLastSession}`);

  // Restore the original value.
  await page.getByRole('switch', { name: /Resume last session/i }).click();
  await page.getByRole('button', { name: 'Save changes' }).click();
  await page.waitForFunction(
    async ({ base, tok }) => {
      const r = await fetch(`${base}/api/settings`, { headers: { Authorization: `Bearer ${tok}` } });
      const s = await r.json();
      return s.general.resumeLastSession === false;
    },
    { base: apiBase, tok: token },
    { timeout: 15000 },
  );
  check('settings restore save works', true);

  // Configurable skip durations: save via Playback settings UI, then restore.
  await page.goto(`${baseUrl}/settings?section=playback`, { waitUntil: 'domcontentloaded' });
  await page.waitForSelector('main', { timeout: 15000 });
  await page.waitForTimeout(700);
  await page.getByLabel(/Skip step/).selectOption('15');
  await page.getByLabel(/Long skip/).selectOption('60');
  await page.getByRole('button', { name: 'Save changes' }).click();
  await page.waitForFunction(
    async ({ base, tok }) => {
      const r = await fetch(`${base}/api/settings`, { headers: { Authorization: `Bearer ${tok}` } });
      const s = await r.json();
      return s.playback.skipSeconds === 15 && s.playback.skipLongSeconds === 60;
    },
    { base: apiBase, tok: token },
    { timeout: 15000 },
  );
  const skipSaved = await api('/api/settings');
  check(
    'skip durations save from Settings ? Playback',
    skipSaved.playback.skipSeconds === 15 && skipSaved.playback.skipLongSeconds === 60,
    `step=${skipSaved.playback.skipSeconds}s ? Shift=${skipSaved.playback.skipLongSeconds}s`,
  );
  await page.screenshot({ path: path.join(outDir, 'ui-04b-settings-playback-skip.png') });
  await api('/api/settings', {
    method: 'PUT',
    body: JSON.stringify({
      ...skipSaved,
      playback: { ...skipSaved.playback, skipSeconds: 10, skipLongSeconds: 30 },
    }),
  });

  await page.goto(`${baseUrl}/settings?section=appearance`, { waitUntil: 'domcontentloaded' });
  await page.waitForTimeout(900);
  await page.screenshot({ path: path.join(outDir, 'ui-05-settings-appearance.png') });
  await page.goto(`${baseUrl}/settings?section=streaming`, { waitUntil: 'domcontentloaded' });
  await page.waitForTimeout(1200);
  await page.screenshot({ path: path.join(outDir, 'ui-06-settings-streaming.png'), fullPage: false });
  await page.goto(`${baseUrl}/settings?section=storage`, { waitUntil: 'domcontentloaded' });
  await page.waitForTimeout(1200);
  await page.screenshot({ path: path.join(outDir, 'ui-07-settings-storage.png') });

  console.log('\n2b) Data & sync: export file, inspect payload, import it back');
  const addonsBeforeSync = await api('/api/addons');
  const providersBeforeSync = await api('/api/providers');
  const historyBeforeSync = await api('/api/history?limit=1000');
  const syncFile = path.join(outDir, 'laflix-data-sync-e2e.json');
  const [download] = await Promise.all([
    page.waitForEvent('download', { timeout: 15000 }),
    page.getByRole('button', { name: 'Export data file' }).click(),
  ]);
  await download.saveAs(syncFile);
  const exported = JSON.parse(fs.readFileSync(syncFile, 'utf8'));
  check(
    'Export data file downloads a v2 payload with add-ons, providers and history',
    exported.version === 2 &&
      Array.isArray(exported.addons) &&
      Array.isArray(exported.providers) &&
      Array.isArray(exported.watchHistory) &&
      Array.isArray(exported.searchHistory) &&
      Array.isArray(exported.progress) &&
      exported.addons.length === addonsBeforeSync.length &&
      exported.providers.length === providersBeforeSync.length &&
      exported.watchHistory.length === historyBeforeSync.length,
    `v${exported.version} · ${exported.addons.length} add-ons · ${exported.providers.length} providers · ${exported.progress.length} progress · ${exported.watchHistory.length} history`,
  );
  await page.locator('input[type="file"]').setInputFiles(syncFile);
  const importDialog = page.getByRole('dialog');
  await importDialog.waitFor({ timeout: 8000 });
  const importDialogText = await importDialog.innerText();
  check(
    'Import preview lists add-ons, providers and history counts',
    /add-ons/i.test(importDialogText) &&
      /providers/i.test(importDialogText) &&
      /history entries/i.test(importDialogText),
    importDialogText.replace(/\s+/g, ' ').slice(0, 220),
  );
  await page.screenshot({ path: path.join(outDir, 'ui-07b-data-sync-import-preview.png') });
  await importDialog.getByRole('button', { name: /^Import data$/ }).click();
  await importDialog.waitFor({ state: 'detached', timeout: 20000 });
  await page.waitForTimeout(1200);
  const addonsAfterSync = await api('/api/addons');
  const providersAfterSync = await api('/api/providers');
  const historyAfterSync = await api('/api/history?limit=1000');
  const providerSecretsOk = providersAfterSync.every((p) => {
    const heads = Array.isArray(p.config?.headers) ? p.config.headers : [];
    return heads.every((h) => typeof h.value === 'string');
  });
  check(
    'Import merges the same file idempotently (no duplicate add-ons/history/providers)',
    addonsAfterSync.length === addonsBeforeSync.length &&
      providersAfterSync.length === providersBeforeSync.length &&
      historyAfterSync.length === historyBeforeSync.length &&
      providerSecretsOk,
    `${addonsAfterSync.length} add-ons · ${providersAfterSync.length} providers · ${historyAfterSync.length} history`,
  );

  console.log('\n3) Search interaction');
  await page.goto(`${baseUrl}/search`, { waitUntil: 'domcontentloaded' });
  const searchInput = page.getByRole('combobox', { name: /Search movies/i });
  await searchInput.waitFor({ timeout: 10000 });
  await searchInput.fill('dune');
  await searchInput.press('Enter');
  await page.waitForFunction(() => /Results for/.test(document.body.innerText), null, { timeout: 30000 });
  await page.waitForTimeout(1500);
  const searchText = await page.locator('body').innerText();
  check('search page shows live results for "dune"', /Dune/i.test(searchText) && /Results for/.test(searchText));
  await page.screenshot({ path: path.join(outDir, 'ui-08-search-dune.png') });

  console.log('\n4) Collections create + delete');
  await page.goto(`${baseUrl}/library?tab=collections`, { waitUntil: 'domcontentloaded' });
  await page.waitForTimeout(1000);
  await page.getByRole('button', { name: /New collection/i }).first().click();
  const colDialog = page.getByRole('dialog');
  await colDialog.waitFor({ timeout: 5000 });
  await colDialog.getByLabel('Name').fill('QA Shelf');
  await colDialog.getByLabel('Description').fill('Created by the UI interaction test');
  await colDialog.getByRole('button', { name: /Create/i }).click();
  await page.waitForFunction(() => /QA Shelf/.test(document.body.innerText), null, { timeout: 15000 });
  const cols = await api('/api/collections');
  const created = cols.find((c) => c.name === 'QA Shelf');
  check('collection created via modal', Boolean(created), created?.id || '');
  await page.waitForTimeout(600);
  await page.screenshot({ path: path.join(outDir, 'ui-09-collection-created.png') });

  if (created) {
    // Open the collection and delete it through the UI.
    await page.goto(`${baseUrl}/library?tab=collections&collection=${created.id}`, { waitUntil: 'domcontentloaded' });
    await page.waitForTimeout(900);
    await page.getByRole('button', { name: /^Delete/i }).first().click();
    const delDialog = page.getByRole('dialog');
    await delDialog.waitFor({ timeout: 5000 });
    await delDialog.getByRole('button', { name: /Delete/i }).click();
    await page.waitForFunction(
      async ({ base, tok }) => {
        const r = await fetch(`${base}/api/collections`, { headers: { Authorization: `Bearer ${tok}` } });
        const list = await r.json();
        return !list.some((c) => c.name === 'QA Shelf');
      },
      { base: apiBase, tok: token },
      { timeout: 15000 },
    );
    const colsAfter = await api('/api/collections');
    check('collection deleted via confirm modal', !colsAfter.some((c) => c.name === 'QA Shelf'));
  }

  console.log('\n5) TV mode & mobile nav smoke');
  await page.goto(`${baseUrl}/?tv=1`, { waitUntil: 'domcontentloaded' });
  await page.waitForTimeout(2500);
  const tvMode = await page.evaluate(() => document.body.dataset.tv);
  check('TV mode query param enables 10-foot mode', tvMode === 'true', `data-tv=${tvMode}`);
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowDown');
  await page.waitForTimeout(500);
  const focused = await page.evaluate(() => {
    const el = document.activeElement;
    return el ? `${el.tagName.toLowerCase()}:${(el.getAttribute('aria-label') || el.textContent || '').trim().slice(0, 40)}` : null;
  });
  check('D-pad arrow keys move focus in TV mode', Boolean(focused), focused || 'nothing focused');
  await page.screenshot({ path: path.join(outDir, 'ui-10-tv-mode.png') });

  check('no uncaught page errors during interaction flow', errors.length === 0, errors.slice(0, 3).join(' | '));
} catch (err) {
  console.error('\nUI FLOW ERROR:', err);
  try {
    await page.screenshot({ path: path.join(outDir, 'ui-failure.png') });
  } catch {}
  failed++;
} finally {
  await browser.close();
}

console.log(failed === 0 ? '\nUI INTERACTION FLOW: ALL CHECKS PASSED' : `\nUI INTERACTION FLOW: ${failed} CHECK(S) FAILED`);
process.exit(failed ? 1 : 0);
