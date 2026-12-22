// Visual + runtime audit for the LAFLIX frontend.
// Usage: node scripts/ui-audit.mjs [baseUrl] [outDir]
// Requires the dev server (npm run dev) and the local API to be running.
import { chromium } from 'playwright-core';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';

const baseUrl = process.argv[2] || 'http://127.0.0.1:5173';
const outDir = process.argv[3] || path.resolve(process.cwd(), '.ui-audit');
fs.mkdirSync(outDir, { recursive: true });

function findChrome() {
  if (process.env.CHROME_PATH && fs.existsSync(process.env.CHROME_PATH)) return process.env.CHROME_PATH;
  const local = process.env.LOCALAPPDATA || path.join(os.homedir(), 'AppData', 'Local');
  const playwrightDir = path.join(local, 'ms-playwright');
  if (fs.existsSync(playwrightDir)) {
    const dirs = fs.readdirSync(playwrightDir).filter((d) => d.startsWith('chromium-')).sort().reverse();
    for (const d of dirs) {
      for (const rel of ['chrome-win64/chrome.exe', 'chrome-win/chrome.exe', 'chrome-linux/chrome', 'chrome-mac/Chromium.app/Contents/MacOS/Chromium']) {
        const candidate = path.join(playwrightDir, d, rel);
        if (fs.existsSync(candidate)) return candidate;
      }
    }
  }
  return undefined;
}

const executablePath = findChrome();
const browser = await chromium.launch({ executablePath, headless: true, args: ['--disable-gpu', '--no-sandbox'] });

const report = { baseUrl, startedAt: new Date().toISOString(), pages: [] };

async function auditPage(name, urlPath, options = {}) {
  const context = await browser.newContext({
    viewport: options.viewport || { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    colorScheme: 'dark',
  });
  const page = await context.newPage();
  const consoleErrors = [];
  const pageErrors = [];
  const failedRequests = [];
  page.on('console', (msg) => {
    if (msg.type() === 'error') consoleErrors.push(msg.text());
  });
  page.on('pageerror', (err) => pageErrors.push(String(err)));
  page.on('requestfailed', (req) => {
    const failure = req.failure()?.errorText || 'failed';
    if (!failure.includes('ERR_ABORTED')) failedRequests.push(`${req.method()} ${req.url()} :: ${failure}`);
  });
  page.on('response', (res) => {
    if (res.status() >= 400) failedRequests.push(`HTTP ${res.status()} ${res.url()}`);
  });

  try {
    await page.goto(`${baseUrl}${urlPath}`, { waitUntil: 'domcontentloaded', timeout: 30000 });
    await page.waitForTimeout(options.waitMs ?? 2500);
    if (options.action) await options.action(page);
    await page.waitForTimeout(options.settleMs ?? 600);
    const file = path.join(outDir, `${name}.png`);
    await page.screenshot({ path: file, fullPage: false });
    const title = await page.title();
    const bodyText = (await page.locator('body').innerText()).replace(/\s+/g, ' ').slice(0, 240);
    report.pages.push({ name, urlPath, file, title, consoleErrors, pageErrors, failedRequests, bodyText });
    console.log(`[audit] ${name}: ${consoleErrors.length} console errors, ${pageErrors.length} page errors, ${failedRequests.length} failed requests`);
  } catch (err) {
    report.pages.push({ name, urlPath, error: String(err), consoleErrors, pageErrors, failedRequests });
    console.error(`[audit] ${name} FAILED: ${err}`);
  } finally {
    await context.close();
  }
}

const targets = JSON.parse(process.env.LAFLIX_AUDIT_TARGETS || 'null') || [
  { name: 'home', urlPath: '/', waitMs: 5000 },
  { name: 'home-mobile', urlPath: '/', waitMs: 4000, viewport: { width: 390, height: 844 } },
  { name: 'discover', urlPath: '/discover', waitMs: 4000 },
  { name: 'movies', urlPath: '/movies', waitMs: 4000 },
  { name: 'series', urlPath: '/series', waitMs: 4000 },
  { name: 'anime', urlPath: '/anime', waitMs: 4000 },
  { name: 'search-idle', urlPath: '/search', waitMs: 2500 },
  { name: 'search-matrix', urlPath: '/search?q=matrix', waitMs: 5000 },
  { name: 'details-movie', urlPath: '/details/movie/tt0816692', waitMs: 3500 },
  { name: 'details-series', urlPath: '/details/series/tt0944947', waitMs: 3500 },
  { name: 'library', urlPath: '/library', waitMs: 2500 },
  { name: 'addons', urlPath: '/addons', waitMs: 3000 },
  { name: 'addons-browse', urlPath: '/addons?tab=browse', waitMs: 9000 },
  { name: 'settings', urlPath: '/settings', waitMs: 2500 },
  { name: 'player', urlPath: '/player', waitMs: 2500 },
];

for (const t of targets) await auditPage(t.name, t.urlPath, t);

fs.writeFileSync(path.join(outDir, 'report.json'), JSON.stringify(report, null, 2));
await browser.close();

let problems = 0;
for (const p of report.pages) {
  if (p.error) { console.log(`\n${p.name} ERROR: ${p.error}`); problems++; }
  if (p.pageErrors?.length) { console.log(`\n${p.name} PAGE ERRORS:`); p.pageErrors.forEach((e) => console.log('  ' + e)); problems++; }
  if (p.consoleErrors?.length) { console.log(`\n${p.name} CONSOLE ERRORS:`); p.consoleErrors.slice(0, 8).forEach((e) => console.log('  ' + e)); problems++; }
  const urls = (p.failedRequests || []).filter((f) => !f.includes('api_not_running'));
  if (urls.length) { console.log(`\n${p.name} FAILED REQUESTS:`); urls.slice(0, 8).forEach((e) => console.log('  ' + e)); }
}
console.log(`\nScreenshots: ${outDir}`);
process.exit(0);
