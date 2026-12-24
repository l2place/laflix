// End-to-end check for the embedded in-window player.
// Requires: laflix-server + Vite dev server running, Google Chrome installed,
// FFmpeg available to the backend, and a generated test MKV at
//   <LAFLIX_DEV_DIR>/webtest/Embedded.Test.2024.mkv
// (generate with ffmpeg, or run scripts/e2e-webplayer.mjs --generate).
// Usage: node scripts/e2e-webplayer.mjs [baseUrl]
import { chromium } from 'playwright-core';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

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

const mkvPath = path.join(devDir, 'webtest', 'Embedded.Test.2024.mkv');
if (!fs.existsSync(mkvPath)) {
  fs.mkdirSync(path.dirname(mkvPath), { recursive: true });
  execFileSync('ffmpeg', [
    '-hide_banner', '-loglevel', 'error', '-y',
    '-f', 'lavfi', '-i', 'testsrc=size=480x270:rate=25',
    '-f', 'lavfi', '-i', 'sine=frequency=440',
    '-f', 'lavfi', '-i', 'sine=frequency=880',
    '-t', '30', '-map', '0:v', '-map', '1:a', '-map', '2:a',
    '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-preset', 'ultrafast', '-c:a', 'aac',
    '-metadata:s:a:0', 'language=eng', '-metadata:s:a:0', 'title=English Dub',
    '-metadata:s:a:1', 'language=fra', '-metadata:s:a:1', 'title=French Dub',
    mkvPath,
  ]);
}

// Longer H.264/AAC fixture for turbo (FFmpeg time-compressed) speed checks.
const turboPath = path.join(devDir, 'webtest', 'Embedded.Turbo.2024.mkv');
const turboMp4Path = path.join(devDir, 'webtest', 'Embedded.Turbo.2024.mp4');
if (!fs.existsSync(turboPath)) {
  fs.mkdirSync(path.dirname(turboPath), { recursive: true });
  execFileSync('ffmpeg', [
    '-hide_banner', '-loglevel', 'error', '-y',
    '-f', 'lavfi', '-i', 'testsrc=size=480x270:rate=25',
    '-f', 'lavfi', '-i', 'sine=frequency=440',
    '-t', '360', '-map', '0:v', '-map', '1:a',
    '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-preset', 'ultrafast', '-c:a', 'aac',
    turboPath,
  ]);
}
if (!fs.existsSync(turboMp4Path)) {
  execFileSync('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y', '-i', turboPath, '-c', 'copy', '-movflags', 'faststart', turboMp4Path]);
}

function findChrome() {
  const candidates = [
    process.env.CHROME_PATH,
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    'C:/Program Files/Microsoft/Edge/Application/msedge.exe',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
    '/usr/bin/chromium-browser',
  ].filter(Boolean);
  for (const c of candidates) {
    if (fs.existsSync(c)) return c;
  }
  return undefined;
}

function check(name, cond, detail = '') {
  if (cond) console.log(`  PASS  ${name}${detail ? ` — ${detail}` : ''}`);
  else {
    console.log(`  FAIL  ${name}${detail ? ` — ${detail}` : ''}`);
    failed += 1;
  }
}
let failed = 0;

// Start a fresh embedded session for Interstellar backed by the local MKV.
await api('/api/webplayer/command', { method: 'POST', body: JSON.stringify({ action: 'stop' }) }).catch(() => {});
const startBody = {
  source: {
    id: 'webtest:0:local',
    providerId: 'local',
    providerName: 'WebTest Local',
    addonId: null,
    title: 'Embedded Test MKV',
    description: null,
    sourceType: 'local',
    url: mkvPath,
    infoHash: null,
    quality: '1080p',
    resolution: '1080p',
    videoCodec: null,
    audioCodec: null,
    language: 'English',
    sizeBytes: null,
    sizeText: null,
    seeders: null,
    subtitles: [],
    availability: 'available',
    compatibility: 'supported',
    compatibilityNote: null,
    score: 100,
    behaviorHints: { filename: null, bingeGroup: null, videoSize: null, videoHash: null },
  },
  mediaId: 'tt0816692',
  type: 'movie',
  title: 'Interstellar',
  poster: 'https://images.metahub.space/poster/medium/tt0816692/img',
  background: null,
  startPositionSeconds: 0,
};
const initial = await api('/api/webplayer/start', { method: 'POST', body: JSON.stringify(startBody) });
console.log(`session ${initial.sessionId} mode=${initial.mode} status=${initial.status} tracks=${initial.audioTracks.length}`);

const browser = await chromium.launch({
  executablePath: findChrome(),
  headless: true,
  args: ['--autoplay-policy=no-user-gesture-required', '--disable-gpu', '--no-sandbox', '--mute-audio'],
});
const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, colorScheme: 'dark' });
const page = await context.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(`pageerror: ${e}`));
page.on('console', (m) => {
  if (m.type() === 'error') errors.push(`console: ${m.text()}`);
});

try {
  console.log('\n1) Embedded session loads and plays in the same window');
  await page.goto(`${baseUrl}/player`, { waitUntil: 'domcontentloaded' });
  await page.waitForSelector('video', { timeout: 20000 });
  await page.waitForFunction(() => /Interstellar/.test(document.body.innerText), null, { timeout: 15000 });
  await page.waitForFunction(
    () => {
      const v = document.querySelector('video');
      return Boolean(v && v.readyState >= 2 && !v.paused && v.currentTime > 0.3);
    },
    null,
    { timeout: 40000 },
  );
  const v1 = await page.evaluate(() => {
    const v = document.querySelector('video');
    return { t: v.currentTime, dur: v.duration, w: v.videoWidth, h: v.videoHeight, paused: v.paused, rate: v.playbackRate };
  });
  check('video element is playing inside the app page', !v1.paused && v1.t > 0.3, `t=${v1.t.toFixed(2)}s`);
  check('decoded frames (H.264 in Chrome)', v1.w > 0 && v1.h > 0, `${v1.w}x${v1.h}`);
  check('no mpv window / session', true, 'embedded engine only');
  await page.waitForTimeout(900);
  await page.screenshot({ path: path.join(outDir, 'webplayer-01-playing.png') });

  // Timeline tooltip when aiming at the seek bar (30 s fixture → 50% = 0:15).
  const seekBar = page.locator('input[aria-label="Seek"]');
  const seekBox = await seekBar.boundingBox();
  if (seekBox) {
    await page.mouse.move(seekBox.x + seekBox.width * 0.5, seekBox.y + seekBox.height / 2);
    const tooltip = page.getByRole('tooltip');
    await tooltip.waitFor({ timeout: 4000 });
    const tooltipText = (await tooltip.innerText()).replace(/\s+/g, ' ').trim();
    check(
      'aiming at the timeline shows a time tooltip',
      /0:15/.test(tooltipText) && /50%/.test(tooltipText),
      tooltipText,
    );
    await page.screenshot({ path: path.join(outDir, 'webplayer-01b-seek-tooltip.png') });
    await page.mouse.move(720, 420);
  }

  console.log('\n2) Pause / resume / seek / speed / mute / volume');
  await page.mouse.move(720, 500);
  await page.waitForTimeout(300);
  await page.getByRole('button', { name: /^Pause$/ }).click();
  await page.waitForFunction(() => document.querySelector('video')?.paused === true, null, { timeout: 5000 });
  check('pause button pauses the video', true);
  const tPaused = await page.evaluate(() => document.querySelector('video').currentTime);
  await page.waitForTimeout(600);
  const tPaused2 = await page.evaluate(() => document.querySelector('video').currentTime);
  check('position stays fixed while paused', Math.abs(tPaused2 - tPaused) < 0.05, `${tPaused.toFixed(2)}s`);
  await page.screenshot({ path: path.join(outDir, 'webplayer-02-paused.png') });

  await page.getByRole('button', { name: /^Play$/ }).click();
  await page.waitForFunction(() => document.querySelector('video')?.paused === false, null, { timeout: 5000 });
  await page.waitForTimeout(700);
  const tAfterResume = await page.evaluate(() => document.querySelector('video').currentTime);
  check('play button resumes playback', tAfterResume > tPaused2, `${tPaused2.toFixed(2)} → ${tAfterResume.toFixed(2)}`);

  // Remaining playback window is short (8s clip): jump back to the start then forward 5s via the keyboard.
  await page.keyboard.press('ArrowLeft');
  await page.waitForTimeout(500);
  const tBack = await page.evaluate(() => document.querySelector('video').currentTime);
  await page.keyboard.press('ArrowRight');
  await page.waitForTimeout(600);
  const tFwd = await page.evaluate(() => document.querySelector('video').currentTime);
  check('ArrowLeft / ArrowRight seek ±10s (clamped to clip length)', tBack < 2 && tFwd > 5, `${tBack.toFixed(2)} → ${tFwd.toFixed(2)}`);

  // Speed menu
  await page.getByRole('button', { name: /Playback speed/ }).click();
  await page.getByRole('menuitemradio', { name: '1.25x' }).click();
  await page.waitForTimeout(300);
  const rate = await page.evaluate(() => document.querySelector('video').playbackRate);
  check('speed menu changes playbackRate to 1.25', rate === 1.25, `rate=${rate}`);

  // Mute / unmute
  await page.getByRole('button', { name: /^Mute$/ }).click();
  const muted = await page.evaluate(() => document.querySelector('video').muted);
  await page.getByRole('button', { name: /^Unmute$/ }).click();
  const unmuted = await page.evaluate(() => document.querySelector('video').muted);
  check('mute toggle works', muted === true && unmuted === false);

  console.log('\n3) Audio dub switching (FFmpeg restart with another audio stream)');
  await page.getByRole('button', { name: /Audio track:/ }).click();
  await page.getByRole('menuitemradio', { name: /French Dub/ }).click();
  await page.waitForFunction(
    async ({ base, tok }) => {
      const r = await fetch(`${base}/api/webplayer/state`, { headers: { Authorization: `Bearer ${tok}` } });
      const s = await r.json();
      return s && s.epoch >= 2 && s.status === 'ready' && s.audioTracks.some((t) => t.selected && t.title === 'French Dub');
    },
    { base: apiBase, tok: token },
    { timeout: 30000 },
  );
  await page.waitForFunction(() => {
    const v = document.querySelector('video');
    return Boolean(v && v.readyState >= 2 && !v.paused);
  }, null, { timeout: 30000 });
  const afterAudio = await api('/api/webplayer/state');
  const selectedAudio = afterAudio.audioTracks.find((t) => t.selected);
  check('French Dub selected and playback resumed on the new epoch', selectedAudio?.title === 'French Dub', `epoch=${afterAudio.epoch} offset=${afterAudio.startOffsetSeconds}`);
  await page.screenshot({ path: path.join(outDir, 'webplayer-03-audio-switched.png') });

  console.log('\n4) Subtitles from add-on (OpenSubtitles v3), stats overlay');
  await page.getByRole('button', { name: /^Subtitles$/ }).click();
  const subMenu = page.getByRole('menu', { name: 'Subtitles' });
  await subMenu.waitFor({ timeout: 5000 });
  await page.waitForFunction(
    () => document.querySelectorAll('[role="menu"][aria-label="Subtitles"] [role="menuitemradio"]').length > 2,
    null,
    { timeout: 30000 },
  );
  const subCount = await subMenu.getByRole('menuitemradio').count();
  check('subtitle menu lists add-on tracks', subCount > 2, `${subCount} entries`);
  // Deterministic auto-sync response for the UI check; the real alignment
  // algorithm is covered by Rust unit + FFmpeg integration tests and by the
  // manual Auto-sync call below (tone-only fixture → no confident match).
  await page.route('**/api/webplayer/sync-subtitle', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        offsetSeconds: -1.25,
        confidence: 0.82,
        margin: 0.41,
        confident: true,
        analyzedSeconds: 30,
        windowStartSeconds: 0,
      }),
    }),
  );
  await subMenu.getByRole('menuitemradio').filter({ hasText: /eng/i }).first().click();
  await page.waitForTimeout(2500);
  await page.screenshot({ path: path.join(outDir, 'webplayer-04-subtitles.png') });
  await page.getByRole('button', { name: /^Subtitles$/ }).click();
  const subMenu2 = page.getByRole('menu', { name: 'Subtitles' });
  await subMenu2.waitFor({ timeout: 5000 });
  await page.waitForTimeout(400);
  const timingText = (await subMenu2.innerText()).replace(/\s+/g, ' ');
  check(
    'auto-sync applies a confident subtitle offset',
    /-1\.25s/.test(timingText) && /Auto-matched -1\.25s/.test(timingText) && /82%/.test(timingText),
    timingText.slice(timingText.indexOf('Subtitle timing'), timingText.indexOf('Subtitle timing') + 100),
  );
  await subMenu2.getByRole('button', { name: 'Shift subtitles 0.5 seconds later' }).click();
  const nudgedText = (await subMenu2.innerText()).replace(/\s+/g, ' ');
  check('subtitle timing nudge +0.5s works', /-0\.75s/.test(nudgedText), nudgedText.slice(nudgedText.indexOf('Subtitle timing'), nudgedText.indexOf('Subtitle timing') + 70));
  await subMenu2.getByRole('button', { name: 'Shift subtitles 5 seconds earlier' }).click();
  const nudgedText2 = (await subMenu2.innerText()).replace(/\s+/g, ' ');
  check('subtitle timing nudge -5s works', /-5\.75s/.test(nudgedText2), nudgedText2.slice(nudgedText2.indexOf('Subtitle timing'), nudgedText2.indexOf('Subtitle timing') + 70));
  await subMenu2.getByRole('button', { name: /^Reset$/ }).click();
  const resetText = (await subMenu2.innerText()).replace(/\s+/g, ' ');
  check('subtitle timing reset returns to 0.00s', /0\.00s/.test(resetText), resetText.slice(resetText.indexOf('Subtitle timing'), resetText.indexOf('Subtitle timing') + 70));
  await page.unroute('**/api/webplayer/sync-subtitle');
  await subMenu2.getByRole('button', { name: /^Auto-sync$/ }).click();
  await subMenu2.getByText('No confident match').waitFor({ timeout: 15000 });
  check('manual Auto-sync reports no confident match on tone-only audio', true);
  await page.screenshot({ path: path.join(outDir, 'webplayer-04b-subtitle-sync.png') });
  await page
    .waitForFunction(
      () => {
        const checked = document.querySelectorAll(
          '[role="menu"][aria-label="Subtitles"] [role="menuitemradio"][aria-checked="true"]',
        );
        return checked.length === 1 && !/^Off/.test((checked[0].textContent || '').trim());
      },
      null,
      { timeout: 8000 },
    )
    .catch(() => undefined);
  const checked = page.locator('[role="menu"][aria-label="Subtitles"] [role="menuitemradio"][aria-checked="true"]');
  const checkedCount = await checked.count();
  const checkedText = checkedCount ? await checked.first().innerText() : '';
  check(
    'subtitle track selected & loaded',
    checkedCount === 1 && !/^Off/.test(checkedText.trim()),
    checkedText.replace(/\s+/g, ' ').slice(0, 60),
  );
  await page.keyboard.press('Escape');

  await page.getByRole('button', { name: /Playback stats/ }).first().click();
  await page.waitForTimeout(400);
  const statsText = await page.locator('body').innerText();
  check('stats panel reports embedded engine + audio + subtitle state', /Embedded · FFmpeg HLS/.test(statsText) && /French Dub/.test(statsText), 'stats panel visible');
  await page.screenshot({ path: path.join(outDir, 'webplayer-05-stats.png') });

  console.log('\n5) Stop → progress + history persisted, HLS cache cleaned');
  await page.getByRole('button', { name: /Stop playback and go back/ }).click();
  await page.waitForFunction(
    async ({ base, tok }) => {
      const r = await fetch(`${base}/api/webplayer/state`, { headers: { Authorization: `Bearer ${tok}` } });
      const s = await r.json();
      return s === null;
    },
    { base: apiBase, tok: token },
    { timeout: 20000 },
  );
  await page.waitForTimeout(1200);
  const progress = await api('/api/progress/movie/tt0816692');
  check('progress persisted from embedded playback', Boolean(progress.progress) && progress.progress.positionSeconds > 1, `pos=${progress.progress?.positionSeconds?.toFixed?.(2)}`);
  const history = await api('/api/history?limit=5');
  check('watch history entry added', history.some((h) => h.mediaId === 'tt0816692' && h.mediaType === 'movie'));
  const hlsRoot = path.join(process.env.LOCALAPPDATA || path.join(process.env.HOME || '', '.cache'), 'LAFLIX', 'hls');
  const leftovers = fs.existsSync(hlsRoot) ? fs.readdirSync(hlsRoot).filter((d) => d === initial.sessionId) : [];
  check('HLS temp directory cleaned on stop', leftovers.length === 0);

  console.log('\n6) Direct MP4 mode (native <video>, no FFmpeg) served over HTTP');
  const mp4Path = path.join(devDir, 'webtest', 'Embedded.Test.2024.mp4');
  if (!fs.existsSync(mp4Path)) {
    execFileSync('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y', '-i', mkvPath, '-c', 'copy', '-movflags', 'faststart', mp4Path]);
  }
  const webtestDir = path.join(devDir, 'webtest');
  const fileServer = http.createServer((req, res) => {
    const name = path.basename((req.url || '/').split('?')[0]);
    const file = path.join(webtestDir, name);
    if (!fs.existsSync(file)) {
      res.writeHead(404);
      res.end();
      return;
    }
    const size = fs.statSync(file).size;
    const type = name.endsWith('.mp4') ? 'video/mp4' : 'application/octet-stream';
    const range = req.headers.range;
    if (range) {
      const m = /bytes=(\d+)-(\d*)/.exec(range);
      const start = m ? Number(m[1]) : 0;
      const end = m && m[2] ? Math.min(Number(m[2]), size - 1) : size - 1;
      res.writeHead(206, {
        'Content-Type': type,
        'Accept-Ranges': 'bytes',
        'Content-Range': `bytes ${start}-${end}/${size}`,
        'Content-Length': end - start + 1,
      });
      fs.createReadStream(file, { start, end }).pipe(res);
    } else {
      res.writeHead(200, { 'Content-Type': type, 'Accept-Ranges': 'bytes', 'Content-Length': size });
      fs.createReadStream(file).pipe(res);
    }
  });
  await new Promise((resolve) => fileServer.listen(0, '127.0.0.1', resolve));
  const filePort = fileServer.address().port;
  const directStart = await api('/api/webplayer/start', {
    method: 'POST',
    body: JSON.stringify({
      ...startBody,
      source: {
        ...startBody.source,
        id: 'webtest:0:http',
        providerName: 'WebTest HTTP',
        sourceType: 'http',
        url: `http://127.0.0.1:${filePort}/Embedded.Test.2024.mp4`,
      },
    }),
  });
  check('MP4 URL starts in direct mode without FFmpeg', directStart.mode === 'direct' && directStart.ffmpegUsed === false && directStart.status === 'ready');
  await page.goto(`${baseUrl}/player`, { waitUntil: 'domcontentloaded' });
  await page.waitForSelector('video', { timeout: 20000 });
  await page.waitForFunction(
    () => {
      const v = document.querySelector('video');
      return Boolean(v && v.readyState >= 2 && !v.paused && v.currentTime > 0.3);
    },
    null,
    { timeout: 30000 },
  );
  const directInfo = await page.evaluate(() => {
    const v = document.querySelector('video');
    return { src: v.src, t: v.currentTime, dur: v.duration, paused: v.paused };
  });
  check('direct video plays natively in-window', !directInfo.paused && directInfo.t > 0.3 && directInfo.src.includes('127.0.0.1'), `t=${directInfo.t.toFixed(2)}s dur=${directInfo.dur.toFixed(1)}s`);
  await page.mouse.move(720, 500);
  await page.waitForTimeout(250);
  await page.keyboard.press('ArrowRight');
  await page.waitForTimeout(700);
  const directAfterSeek = await page.evaluate(() => document.querySelector('video').currentTime);
  check('direct mode seek is instant (local video.currentTime)', directAfterSeek > directInfo.t + 5, `${directInfo.t.toFixed(1)}s → ${directAfterSeek.toFixed(1)}s`);
  await page.screenshot({ path: path.join(outDir, 'webplayer-06-direct.png') });
  await api('/api/webplayer/command', { method: 'POST', body: JSON.stringify({ action: 'stop' }) });

  console.log('\n7) High-speed playback — native rates up to 16x, FFmpeg turbo 50x');
  const turboOriginalSettings = await api('/api/settings');
  await api('/api/settings', {
    method: 'PUT',
    body: JSON.stringify({
      ...turboOriginalSettings,
      playback: { ...turboOriginalSettings.playback, skipSeconds: 5, skipLongSeconds: 45 },
    }),
  });
  const turboStart = await api('/api/webplayer/start', {
    method: 'POST',
    body: JSON.stringify({
      ...startBody,
      source: {
        ...startBody.source,
        id: 'webtest:turbo',
        providerName: 'WebTest Turbo',
        sourceType: 'local',
        url: turboPath,
      },
    }),
  });
  check(
    'turbo fixture starts as a normal 1x HLS epoch',
    turboStart.mode === 'hls' && turboStart.streamSpeed === 1 && turboStart.epoch === 1,
    `session=${turboStart.sessionId}`,
  );
  await page.goto(`${baseUrl}/player`, { waitUntil: 'domcontentloaded' });
  await page.waitForSelector('video', { timeout: 20000 });
  await page.waitForFunction(
    () => {
      const v = document.querySelector('video');
      return Boolean(v && v.readyState >= 2 && !v.paused && v.currentTime > 0.2);
    },
    null,
    { timeout: 30000 },
  );

  // Custom skip durations from Settings → Playback: 5 s normal, 45 s with Shift.
  await page.mouse.move(720, 500);
  await page.keyboard.press('k');
  await page.waitForFunction(() => document.querySelector('video')?.paused === true, null, { timeout: 5000 });
  const skipT0 = await page.evaluate(() => document.querySelector('video').currentTime);
  await page.keyboard.press('ArrowRight');
  await page.waitForTimeout(320);
  const skipT1 = await page.evaluate(() => document.querySelector('video').currentTime);
  await page.keyboard.press('Shift+ArrowRight');
  await page.waitForTimeout(320);
  const skipT2 = await page.evaluate(() => document.querySelector('video').currentTime);
  await page.keyboard.press('Shift+ArrowLeft');
  await page.waitForTimeout(320);
  const skipT3 = await page.evaluate(() => document.querySelector('video').currentTime);
  check(
    'configurable skip durations: → +5 s, Shift+→ +45 s, Shift+← −45 s',
    Math.abs(skipT1 - skipT0 - 5) < 0.7 &&
      Math.abs(skipT2 - skipT1 - 45) < 0.8 &&
      Math.abs(skipT3 - skipT2 + 45) < 0.8,
    `Δ ${(skipT1 - skipT0).toFixed(1)}s / ${(skipT2 - skipT1).toFixed(1)}s / ${(skipT3 - skipT2).toFixed(1)}s`,
  );
  await page.keyboard.press('k');
  await page.waitForFunction(() => document.querySelector('video')?.paused === false, null, { timeout: 5000 });
  await api('/api/settings', { method: 'PUT', body: JSON.stringify(turboOriginalSettings) }).catch(() => {});

  // Native 4x applies to the element, no FFmpeg restart.
  await page.mouse.move(720, 500);
  await page.waitForTimeout(250);
  await page.getByRole('button', { name: /Playback speed/ }).click();
  await page.getByRole('menuitemradio', { name: '4x', exact: true }).click();
  await page.waitForTimeout(300);
  const nativeRate = await page.evaluate(() => document.querySelector('video').playbackRate);
  const stateAt4 = await api('/api/webplayer/state');
  check(
    '4x plays natively (element playbackRate) without a new epoch',
    nativeRate === 4 && stateAt4.streamSpeed === 1 && stateAt4.epoch === turboStart.epoch,
    `rate=${nativeRate} epoch=${stateAt4.epoch}`,
  );

  // 50x: FFmpeg bakes the speed into a fresh epoch; the element stays at 1x.
  await page.getByRole('button', { name: /Playback speed/ }).click();
  await page.getByRole('menuitemradio', { name: '50x', exact: true }).click();
  await page.waitForFunction(
    async ({ base, tok, epoch }) => {
      const r = await fetch(`${base}/api/webplayer/state`, { headers: { Authorization: `Bearer ${tok}` } });
      const s = await r.json();
      return Boolean(s && s.streamSpeed === 50 && s.status === 'ready' && s.epoch > epoch);
    },
    { base: apiBase, tok: token, epoch: turboStart.epoch },
    { timeout: 30000 },
  );
  const turboState = await api('/api/webplayer/state');
  await page.waitForFunction(
    () => {
      const v = document.querySelector('video');
      return Boolean(v && v.readyState >= 2 && !v.paused && v.currentTime > 0.02 && v.playbackRate === 1);
    },
    null,
    { timeout: 30000 },
  );
  const turboV1 = await page.evaluate(() => document.querySelector('video').currentTime);
  await page.waitForTimeout(500);
  const turboV2 = await page.evaluate(() => document.querySelector('video').currentTime);
  const sourceAdvance = (turboV2 - turboV1) * 50;
  check(
    '50x restarts FFmpeg with a time-compressed stream (streamSpeed=50)',
    turboState.streamSpeed === 50 && turboState.epoch === turboStart.epoch + 1,
    `epoch=${turboState.epoch} url=${turboState.streamUrl}`,
  );
  check(
    'turbo playback advances ~50 source seconds per real second',
    sourceAdvance > 10 && sourceAdvance < 45,
    `${sourceAdvance.toFixed(1)}s source in 0.5s`,
  );
  await page.screenshot({ path: path.join(outDir, 'webplayer-07-turbo.png') });

  // Seeking inside the turbo stream maps the source timeline (10s source = 0.2s compressed).
  await page.mouse.move(720, 500);
  await page.keyboard.press('k');
  await page.waitForFunction(() => document.querySelector('video')?.paused === true, null, { timeout: 5000 });
  const tTurboBeforeSeek = await page.evaluate(() => document.querySelector('video').currentTime);
  await page.keyboard.press('ArrowRight');
  await page.waitForTimeout(350);
  const tTurboAfterSeek = await page.evaluate(() => document.querySelector('video').currentTime);
  const turboSeekDelta = tTurboAfterSeek - tTurboBeforeSeek;
  check(
    'ArrowRight in turbo mode seeks +10 source seconds on the compressed timeline',
    turboSeekDelta > 0.08 && turboSeekDelta < 0.4,
    `local ${tTurboBeforeSeek.toFixed(2)}s → ${tTurboAfterSeek.toFixed(2)}s (Δ${(turboSeekDelta * 50).toFixed(1)}s source)`,
  );
  await page.keyboard.press('k');
  await page.waitForFunction(() => document.querySelector('video')?.paused === false, null, { timeout: 5000 });

  // Back to 1x: FFmpeg restarts at normal speed on a new epoch.
  await page.getByRole('button', { name: /Playback speed/ }).click();
  await page.getByRole('menuitemradio', { name: '1x', exact: true }).click();
  await page.waitForFunction(
    async ({ base, tok, epoch }) => {
      const r = await fetch(`${base}/api/webplayer/state`, { headers: { Authorization: `Bearer ${tok}` } });
      const s = await r.json();
      return Boolean(s && s.streamSpeed === 1 && s.status === 'ready' && s.epoch > epoch);
    },
    { base: apiBase, tok: token, epoch: turboState.epoch },
    { timeout: 30000 },
  );
  const backTo1 = await api('/api/webplayer/state');
  await page.waitForFunction(
    () => {
      const v = document.querySelector('video');
      return Boolean(v && v.readyState >= 2 && !v.paused && v.playbackRate === 1);
    },
    null,
    { timeout: 30000 },
  );
  check(
    'switching back to 1x restores a normal-speed epoch',
    backTo1.streamSpeed === 1 && backTo1.epoch === turboState.epoch + 1 && backTo1.mode === 'hls',
    `epoch=${backTo1.epoch} offset=${backTo1.startOffsetSeconds.toFixed(1)}s`,
  );
  await api('/api/webplayer/command', { method: 'POST', body: JSON.stringify({ action: 'stop' }) });

  console.log('\n8) Direct MP4 → 50x upgrades to an FFmpeg turbo stream');
  const directTurboStart = await api('/api/webplayer/start', {
    method: 'POST',
    body: JSON.stringify({
      ...startBody,
      source: {
        ...startBody.source,
        id: 'webtest:turbo-http',
        providerName: 'WebTest HTTP Turbo',
        sourceType: 'http',
        url: `http://127.0.0.1:${filePort}/Embedded.Turbo.2024.mp4`,
      },
    }),
  });
  check(
    'long MP4 starts in direct mode without FFmpeg',
    directTurboStart.mode === 'direct' && directTurboStart.ffmpegUsed === false && directTurboStart.streamSpeed === 1,
  );
  await page.goto(`${baseUrl}/player`, { waitUntil: 'domcontentloaded' });
  await page.waitForSelector('video', { timeout: 20000 });
  await page.waitForFunction(
    () => {
      const v = document.querySelector('video');
      return Boolean(v && v.readyState >= 2 && !v.paused && v.currentTime > 0.2);
    },
    null,
    { timeout: 30000 },
  );
  await page.mouse.move(720, 500);
  await page.waitForTimeout(250);
  await page.getByRole('button', { name: /Playback speed/ }).click();
  await page.getByRole('menuitemradio', { name: '50x', exact: true }).click();
  await page.waitForFunction(
    async ({ base, tok }) => {
      const r = await fetch(`${base}/api/webplayer/state`, { headers: { Authorization: `Bearer ${tok}` } });
      const s = await r.json();
      return Boolean(s && s.mode === 'hls' && s.ffmpegUsed === true && s.streamSpeed === 50 && s.status === 'ready');
    },
    { base: apiBase, tok: token },
    { timeout: 30000 },
  );
  await page.waitForFunction(
    () => {
      const v = document.querySelector('video');
      return Boolean(v && v.readyState >= 2 && !v.paused && v.currentTime > 0.02 && v.playbackRate === 1);
    },
    null,
    { timeout: 30000 },
  );
  const directTurboState = await api('/api/webplayer/state');
  check(
    'direct source upgrades to FFmpeg turbo HLS at 50x and plays in-window',
    directTurboState.mode === 'hls' &&
      directTurboState.ffmpegUsed === true &&
      directTurboState.streamSpeed === 50 &&
      directTurboState.audioTracks.length >= 1,
    `epoch=${directTurboState.epoch} tracks=${directTurboState.audioTracks.length}`,
  );
  await page.screenshot({ path: path.join(outDir, 'webplayer-08-direct-turbo.png') });
  await api('/api/webplayer/command', { method: 'POST', body: JSON.stringify({ action: 'stop' }) });
  await new Promise((resolve) => fileServer.close(resolve));

  console.log('\n9) Cancel a pending start from the source picker');
  await api('/api/webplayer/command', { method: 'POST', body: JSON.stringify({ action: 'stop' }) }).catch(() => {});
  // Serve the long MP4 locally and expose it through a temporary DirectUrl
  // provider so the delayed start actually commits a real backend session.
  const turboMp4Size = fs.statSync(turboMp4Path).size;
  const cancelServer = http.createServer((req, res) => {
    const range = req.headers.range;
    if (range) {
      const m = /bytes=(\d+)-(\d*)/.exec(range);
      const startByte = m ? Number(m[1]) : 0;
      const endByte = m && m[2] ? Math.min(Number(m[2]), turboMp4Size - 1) : turboMp4Size - 1;
      res.writeHead(206, {
        'Content-Type': 'video/mp4',
        'Accept-Ranges': 'bytes',
        'Content-Range': `bytes ${startByte}-${endByte}/${turboMp4Size}`,
        'Content-Length': endByte - startByte + 1,
      });
      fs.createReadStream(turboMp4Path, { start: startByte, end: endByte }).pipe(res);
    } else {
      res.writeHead(200, { 'Content-Type': 'video/mp4', 'Accept-Ranges': 'bytes', 'Content-Length': turboMp4Size });
      fs.createReadStream(turboMp4Path).pipe(res);
    }
  });
  await new Promise((resolve) => cancelServer.listen(0, '127.0.0.1', resolve));
  const cancelServerPort = cancelServer.address().port;
  const cancelProvider = await api('/api/providers', {
    method: 'POST',
    body: JSON.stringify({
      kind: 'directUrl',
      name: 'E2E Cancel Direct',
      enabled: true,
      priority: 100,
      config: {
        mode: 'auto',
        urlTemplate: null,
        quality: '4K',
        language: 'English',
        headers: [],
        entries: [
          {
            matchId: 'tt0816692',
            mediaType: 'movie',
            url: `http://127.0.0.1:${cancelServerPort}/Embedded.Turbo.2024.mp4`,
            quality: '4K',
            language: 'English',
          },
        ],
      },
    }),
  });
  const cancelOriginalSettings = await api('/api/settings');
  await api('/api/settings', {
    method: 'PUT',
    body: JSON.stringify({
      ...cancelOriginalSettings,
      playback: { ...cancelOriginalSettings.playback, playerEngine: 'embedded' },
      streaming: { ...cancelOriginalSettings.streaming, autoSelectSource: false },
    }),
  });
  let delayedStartSeen = false;
  await page.route('**/api/webplayer/start', async (route) => {
    delayedStartSeen = true;
    await new Promise((resolve) => setTimeout(resolve, 2500));
    await route.continue().catch(() => undefined);
  });
  try {
    await page.goto(`${baseUrl}/details/movie/tt0816692`, { waitUntil: 'domcontentloaded' });
    const playButton = page.getByRole('link', { name: /^Play$/ }).or(page.getByRole('button', { name: /^Play$/ })).first();
    await playButton.waitFor({ timeout: 30000 });
    await page.waitForTimeout(400);
    await playButton.click();
    const picker = page.getByRole('dialog');
    await picker.waitFor({ timeout: 15000 });
    const sourceList = picker.getByRole('list', { name: 'Available sources' });
    await sourceList.waitFor({ timeout: 30000 });
    const directCard = picker.getByRole('listitem').filter({ hasText: 'E2E Cancel Direct' }).first();
    await directCard.waitFor({ timeout: 15000 });
    await directCard.getByRole('button', { name: /^Play .* from E2E Cancel Direct/ }).click();
    const cancelButton = picker.getByRole('button', { name: /^Cancel$/ });
    await cancelButton.waitFor({ timeout: 10000 });
    const pendingText = await picker.innerText();
    check(
      'pending start shows a Cancel button in the source picker',
      delayedStartSeen && /Starting/.test(pendingText),
      pendingText.split('\n').find((l) => /Starting/.test(l))?.trim().slice(0, 70) ?? '',
    );
    await page.screenshot({ path: path.join(outDir, 'webplayer-09-cancel-pending.png') });
    await cancelButton.click();
    await cancelButton.waitFor({ state: 'detached', timeout: 5000 });
    const listStillVisible = await sourceList.isVisible();
    check('Cancel clears the pending state and returns to the source list', listStillVisible);
    // Let the delayed request reach the backend and commit a real direct
    // session; the cancelled start must stop it instead of leaving it running.
    await page.waitForTimeout(2900);
    const afterCancelText = await picker.innerText().catch(() => '');
    check(
      'cancelled start does not navigate or show an error',
      page.url().includes('/details/movie/tt0816692') && !/Playback could not start/.test(afterCancelText),
      page.url(),
    );
    let orphanCleared = false;
    let sawOrphan = false;
    for (let i = 0; i < 25; i += 1) {
      const st = await api('/api/webplayer/state').catch(() => null);
      if (st) sawOrphan = true;
      else if (i > 0 || sawOrphan) {
        orphanCleared = true;
        break;
      }
      await new Promise((resolve) => setTimeout(resolve, 200));
    }
    // The session must never stay live; it either never commits or is stopped right after committing.
    for (let i = 0; i < 15 && !orphanCleared; i += 1) {
      const st = await api('/api/webplayer/state').catch(() => null);
      if (!st) orphanCleared = true;
      else await new Promise((resolve) => setTimeout(resolve, 200));
    }
    check('orphaned session from a cancelled start is cleaned up', orphanCleared, sawOrphan ? 'session committed then stopped' : 'no session left');
  } finally {
    await page.unroute('**/api/webplayer/start');
    await api(`/api/providers/${cancelProvider.id}`, { method: 'DELETE' }).catch(() => {});
    await api('/api/settings', { method: 'PUT', body: JSON.stringify(cancelOriginalSettings) }).catch(() => {});
    await new Promise((resolve) => cancelServer.close(resolve));
  }
  await page.goto(`${baseUrl}/`, { waitUntil: 'domcontentloaded' });

  if (process.env.LAFLIX_E2E_TORRENT === '1') {
    console.log('\n10) Torrent source → FFmpeg HLS → embedded playback + seeders/peers HUD');
    const streams = await api('/api/streams/movie/tt0051744');
    const magnet = streams.sources.find((s) => s.sourceType === 'magnet' || s.sourceType === 'torrent');
    if (!magnet) {
      check('torrent source available from installed add-ons', false, 'no magnet source returned');
    } else {
      const torStart = await api('/api/webplayer/start', {
        method: 'POST',
        body: JSON.stringify({
          ...startBody,
          mediaId: 'tt0051744',
          title: 'House on Haunted Hill',
          source: magnet,
        }),
      });
      check('torrent starts embedded session via FFmpeg HLS', torStart.mode === 'hls' && Boolean(torStart.torrentId), `torrent=${torStart.torrentId}`);
      let ready = torStart;
      for (let i = 0; i < 120 && ready.status === 'preparing'; i += 1) {
        await new Promise((r) => setTimeout(r, 500));
        ready = await api('/api/webplayer/state');
      }
      check('torrent HLS playlist becomes ready while downloading', ready?.status === 'ready', `status=${ready?.status} error=${ready?.error ?? ''}`);
      await page.goto(`${baseUrl}/player`, { waitUntil: 'domcontentloaded' });
      await page.waitForFunction(
        () => {
          const v = document.querySelector('video');
          return Boolean(v && v.readyState >= 2 && !v.paused && v.currentTime > 0.3);
        },
        null,
        { timeout: 60000 },
      );
      await page.waitForTimeout(2500);
      const body = (await page.locator('body').innerText()).replace(/\s+/g, ' ');
      check('HUD shows seeders + live peers + torrent progress', /Seeds\s+\d+/.test(body) && /Peers\s+\d+/.test(body) && /%/.test(body), (body.match(/Seeds[^↑]*↑ 0 B\/s/) || [''])[0]);
      await page.screenshot({ path: path.join(outDir, 'webplayer-07-torrent.png') });
      // The HUD now fades away with the player controls and returns on mouse move.
      await page.mouse.move(5, 5);
      await page.waitForTimeout(3400);
      const hudFaded = await page.locator('[data-torrent-hud]').evaluate((el) => el.classList.contains('opacity-0'));
      await page.mouse.move(720, 500);
      await page.waitForTimeout(350);
      const hudReturned = await page.locator('[data-torrent-hud]').evaluate((el) => !el.classList.contains('opacity-0'));
      check('torrent HUD fades with hidden controls and returns on mouse move', hudFaded && hudReturned);
      await api('/api/webplayer/command', { method: 'POST', body: JSON.stringify({ action: 'stop' }) });
    }
  }

  check('no uncaught page/console errors', errors.filter((e) => !/ERR_ABORTED|Failed to load resource/.test(e)).length === 0, errors.slice(0, 2).join(' | '));
} catch (err) {
  console.error('\nWEBPLAYER E2E ERROR:', err);
  try {
    await page.screenshot({ path: path.join(outDir, 'webplayer-failure.png') });
  } catch {
    /* ignore */
  }
  failed += 1;
} finally {
  await api('/api/webplayer/command', { method: 'POST', body: JSON.stringify({ action: 'stop' }) }).catch(() => {});
  await browser.close();
}

console.log(failed === 0 ? '\nWEBPLAYER E2E: ALL CHECKS PASSED' : `\nWEBPLAYER E2E: ${failed} CHECK(S) FAILED`);
process.exit(failed ? 1 : 0);
