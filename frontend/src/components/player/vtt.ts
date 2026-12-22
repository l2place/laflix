/**
 * Minimal WebVTT cue parser for the embedded player's subtitle overlay.
 * Handles WEBVTT headers, NOTE/STYLE/REGION blocks, cue ids, timestamps with or
 * without hours, cue settings after the timestamp line, and multi-line text.
 */
export interface VttCue {
  start: number;
  end: number;
  text: string;
}

/** Parse `[HH:]MM:SS.mmm` (or comma decimals) into seconds. */
export function parseVttTimestamp(raw: string): number | null {
  const match = raw.trim().match(/^(?:(\d+):)?(\d{1,2}):(\d{2})[.,](\d{3})$/);
  if (!match) return null;
  const hours = match[1] ? Number(match[1]) : 0;
  const minutes = Number(match[2]);
  const seconds = Number(match[3]);
  const ms = Number(match[4]);
  return hours * 3600 + minutes * 60 + seconds + ms / 1000;
}

function stripTags(text: string): string {
  return text
    .replace(/<[^>]*>/g, '')
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&nbsp;/g, ' ')
    .replace(/&lrm;|&rlm;/g, '');
}

export function parseVtt(content: string): VttCue[] {
  const text = content.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n');
  const blocks = text.split(/\n{2,}/);
  const cues: VttCue[] = [];
  for (const rawBlock of blocks) {
    const lines = rawBlock.split('\n').map((l) => l.trimEnd()).filter((l) => l.length > 0);
    if (lines.length === 0) continue;
    const first = lines[0]!.trim();
    if (/^WEBVTT/.test(first) || /^NOTE\b/.test(first) || /^STYLE\b/.test(first) || /^REGION\b/.test(first)) {
      continue;
    }
    // Timestamp line is either the first line or the second line (after a cue id).
    let timingIndex = lines.findIndex((l) => l.includes('-->'));
    if (timingIndex === -1) continue;
    const timing = lines[timingIndex]!;
    const [startRaw, rest] = timing.split('-->');
    if (!startRaw || !rest) continue;
    const endRaw = rest.trim().split(/\s+/)[0] ?? '';
    const start = parseVttTimestamp(startRaw);
    const end = parseVttTimestamp(endRaw);
    if (start === null || end === null || end <= start) continue;
    const body = lines
      .slice(timingIndex + 1)
      .map((l) => stripTags(l).trim())
      .filter((l) => l.length > 0)
      .join('\n');
    if (!body) continue;
    cues.push({ start, end, text: body });
  }
  cues.sort((a, b) => a.start - b.start);
  return cues;
}

/** Return the cue active at `time` (seconds), if any. */
export function activeCue(cues: VttCue[], time: number): VttCue | null {
  // Cues are sorted by start; linear scan is fine for typical subtitle sizes,
  // binary search keeps it cheap even for very large files.
  let lo = 0;
  let hi = cues.length - 1;
  let candidate = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (cues[mid]!.start <= time) {
      candidate = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  for (let i = candidate; i >= 0 && i >= candidate - 4; i -= 1) {
    const cue = cues[i]!;
    if (cue.start <= time && time < cue.end) return cue;
  }
  return null;
}
