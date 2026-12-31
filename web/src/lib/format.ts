import type { MetaItem, ParsedStream, Stream } from './types';

export function metaKey(m: Pick<MetaItem, 'type' | 'id'>): string {
  return `${m.type}:${m.id}`;
}

export function fmtRuntime(mins?: string | number): string {
  if (!mins) return '';
  const n = typeof mins === 'number' ? mins : parseInt(String(mins), 10);
  if (!isFinite(n) || n <= 0) return '';
  return n >= 60 ? `${Math.floor(n / 60)}h ${n % 60}m` : `${n}m`;
}

export function yearOf(m: MetaItem): string {
  const rel = m.releaseInfo || m.released || '';
  const match = String(rel).match(/\d{4}/);
  return match ? match[0] : '';
}

export function typeLabel(type: string): string {
  if (type === 'movie') return 'Film';
  if (type === 'series') return 'Series';
  return type ? type[0].toUpperCase() + type.slice(1) : '';
}

export function fmtTime(seconds: number): string {
  if (!isFinite(seconds) || seconds < 0) return '0:00';
  const total = Math.floor(seconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}` : `${m}:${String(s).padStart(2, '0')}`;
}

export function parseSize(text?: string): number {
  if (!text) return 0;
  const m = text.match(/([\d.]+)\s*(KB|MB|GB|TB|B)/i);
  if (!m) return 0;
  const n = parseFloat(m[1]);
  const unit = m[2].toUpperCase();
  const mult: Record<string, number> = { B: 1, KB: 1024, MB: 1024 ** 2, GB: 1024 ** 3, TB: 1024 ** 4 };
  return n * (mult[unit] || 0);
}

export function fmtBytes(bytes?: number): string {
  if (!bytes || !isFinite(bytes)) return '';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return `${v >= 100 ? v.toFixed(0) : v.toFixed(v >= 10 ? 1 : 2)} ${units[i]}`;
}

export function parseStream(s: Stream): ParsedStream {
  const name = s.name || '';
  const title = s.title || s.description || '';
  const combined = `${name}\n${title}`;
  const kind: ParsedStream['kind'] = s.infoHash ? 'torrent' : s.url ? 'direct' : s.ytId ? 'yt' : s.externalUrl ? 'external' : 'external';
  const qualityMatch = combined.match(/\b(2160p|4K|UHD|1440p|1080p|720p|480p|360p|HD|SD|CAM|HDRip|WEB-?DL|BluRay|REMUX)\b/i);
  const quality = qualityMatch ? qualityMatch[1].toUpperCase().replace('WEB-DL', 'WEB-DL') : undefined;
  let seeders: number | undefined;
  const sm = combined.match(/(?:👤|👥|Seeders?[:\s]*)\s*(\d[\d,]*)/i);
  if (sm) seeders = parseInt(sm[1].replace(/,/g, ''), 10);
  let size: string | undefined;
  const zm = combined.match(/(?:💾|💿|Size[:\s]*)\s*([\d.]+\s*(?:KB|MB|GB|TB))/i);
  if (zm) size = zm[1].replace(/\s+/, ' ');
  if (!size && s.behaviorHints?.videoSize) size = fmtBytes(Number(s.behaviorHints.videoSize));
  let tracker: string | undefined;
  const tm = combined.match(/(?:⚙️|⚙|🔗|Tracker[:\s]*)\s*([^\n]+)/i);
  if (tm) {
    const raw = tm[1].trim();
    tracker = raw.split(/\s{2,}|\s*👤|\s*💾/)[0].trim();
    if (tracker.length > 48) tracker = tracker.slice(0, 48) + '…';
  }
  const langs: string[] = [];
  const langRe = /\b(MULTI|FRENCH|GERMAN|SPANISH|ITALIAN|HINDI|TAMIL|TELUGU|JAPANESE|KOREAN|ENGLISH|RUSSIAN|ARABIC|PORTUGUESE|LATINO|DUAL)\b/gi;
  const lm = combined.match(langRe);
  if (lm) langs.push(...new Set(lm.map((x) => x.toUpperCase())));
  const fileName = s.behaviorHints?.filename || undefined;
  const provider = s.addonName || [];
  return {
    kind,
    quality,
    seeders,
    size,
    sizeBytes: parseSize(size),
    tracker,
    provider: typeof provider === 'string' ? provider : undefined,
    languages: langs,
    fileName,
  };
}

/** SRT and WebVTT share most cue syntax once the header is normalised. */
export function parseSubtitles(raw: string): Array<{ start: number; end: number; text: string }> {
  const text = raw.replace(/\r\n?/g, '\n').replace(/^\uFEFF/, '');
  const lines = text.split('\n');
  const cues: Array<{ start: number; end: number; text: string }> = [];
  const ts = (v: string): number => {
    const m = v.trim().match(/(?:(\d+):)?(\d{1,2}):(\d{1,2})[.,](\d{1,3})/);
    if (!m) return NaN;
    return (parseInt(m[1] || '0', 10) * 3600 + parseInt(m[2], 10) * 60 + parseInt(m[3], 10)) * 1000 + parseInt(m[4].padEnd(3, '0'), 10);
  };
  let i = 0;
  while (i < lines.length) {
    const line = lines[i].trim();
    if (!line) { i++; continue; }
    if (/^WEBVTT|^NOTE|^STYLE|^REGION/.test(line)) { i++; continue; }
    if (!line.includes('-->')) { i++; continue; }
    const [a, b] = line.split('-->');
    const start = ts(a);
    const end = ts(b.split(/\s/)[0] || b);
    i++;
    const body: string[] = [];
    while (i < lines.length && lines[i].trim() !== '') { body.push(lines[i].replace(/<[^>]+>/g, '').trim()); i++; }
    if (isFinite(start) && isFinite(end)) {
      cues.push({ start, end, text: body.join('\n') });
    }
  }
  return cues;
}

export function cueAt(cues: Array<{ start: number; end: number; text: string }>, ms: number): string {
  // Subtitle files can be unsorted; scan is bounded to a few thousand cues.
  for (const c of cues) if (ms >= c.start && ms <= c.end) return c.text;
  return '';
}

export function normalizeUrl(u: string): string {
  const t = u.trim();
  if (!t) return '';
  return /^https?:\/\//i.test(t) ? t : `https://${t}`;
}
