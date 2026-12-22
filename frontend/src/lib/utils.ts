import { clsx, type ClassValue } from 'clsx';
import { twMerge } from 'tailwind-merge';
import type { MediaRefRequest, MediaSummary, SourceType } from '@/types/api';

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes) || bytes <= 0) return '—';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 100 || unit === 0 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`;
}

export function formatSeconds(total: number | null | undefined, opts: { compact?: boolean } = {}): string {
  if (total === null || total === undefined || !Number.isFinite(total) || total < 0) return '0:00';
  const s = Math.floor(total % 60);
  const m = Math.floor((total / 60) % 60);
  const h = Math.floor(total / 3600);
  const ss = String(s).padStart(2, '0');
  if (h > 0) return `${h}:${String(m).padStart(2, '0')}:${ss}`;
  if (opts.compact && h === 0 && m === 0) return `${s}s`;
  return `${m}:${ss}`;
}

export function formatRuntime(runtime: string | null | undefined): string | null {
  if (!runtime) return null;
  const mins = extractMinutes(runtime);
  if (mins === null) return runtime;
  return formatMinutes(mins);
}

export function extractMinutes(runtime: string | null | undefined): number | null {
  if (!runtime) return null;
  const match = runtime.match(/(\d+)\s*min/i);
  return match ? Number(match[1]) : null;
}

export function formatMinutes(mins: number): string {
  if (!Number.isFinite(mins) || mins <= 0) return '';
  const h = Math.floor(mins / 60);
  const m = Math.round(mins % 60);
  if (h <= 0) return `${m}m`;
  if (m === 0) return `${h}h`;
  return `${h}h ${m}m`;
}

export function formatRating(rating: number | null | undefined): string | null {
  if (rating === null || rating === undefined || !Number.isFinite(rating) || rating <= 0) return null;
  return rating.toFixed(1);
}

export function relativeTime(iso: string | null | undefined): string {
  if (!iso) return '';
  const then = new Date(iso).getTime();
  if (Number.isNaN(then)) return '';
  const diff = Date.now() - then;
  const mins = Math.round(diff / 60_000);
  if (mins < 1) return 'just now';
  if (mins < 60) return `${mins}m ago`;
  const hours = Math.round(mins / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.round(hours / 24);
  if (days < 30) return `${days}d ago`;
  const months = Math.round(days / 30);
  if (months < 12) return `${months}mo ago`;
  return `${Math.round(months / 12)}y ago`;
}

export function mediaRefFrom(media: MediaSummary): MediaRefRequest {
  return {
    mediaId: media.id,
    type: media.type,
    name: media.name,
    poster: media.poster,
    year: media.year ?? media.releaseInfo ?? null,
    addonId: media.addonId,
  };
}

export function mediaYear(media: Pick<MediaSummary, 'year' | 'releaseInfo'>): string | null {
  return media.year ?? media.releaseInfo ?? null;
}

export const SOURCE_TYPE_LABEL: Record<SourceType, string> = {
  torrent: 'Torrent',
  magnet: 'Magnet',
  http: 'HTTP',
  hls: 'HLS',
  dash: 'MPEG-DASH',
  local: 'Local file',
  personalMedia: 'Personal media',
  external: 'External',
  unknown: 'Unknown',
};

export const QUALITY_ORDER = ['2160p', '1440p', '1080p', '720p', '480p', '360p'];

export function normalizeResolution(label: string | null | undefined): string | null {
  if (!label) return null;
  const cleaned = label.toLowerCase().replace(/\s+/g, '');
  if (['4k', 'uhd', '2160p'].includes(cleaned)) return '2160p';
  const match = cleaned.match(/(2160|1440|1080|720|480|360)p?/);
  if (match) return `${match[1]}p`;
  return null;
}

export function qualityLabel(label: string | null | undefined): string | null {
  const norm = normalizeResolution(label);
  if (!norm) return null;
  return norm === '2160p' ? '4K' : norm;
}

export function mediaTitleKey(media: Pick<MediaSummary, 'type' | 'id'>) {
  return `${media.type}:${media.id}`;
}

export function truncateMiddle(value: string, max = 48): string {
  if (value.length <= max) return value;
  const half = Math.floor((max - 1) / 2);
  return `${value.slice(0, half)}…${value.slice(-half)}`;
}

export function isValidHttpUrl(value: string): boolean {
  try {
    const url = new URL(value);
    return url.protocol === 'http:' || url.protocol === 'https:';
  } catch {
    return false;
  }
}

export function isSeriesLike(type: string | null | undefined): boolean {
  return type === 'series' || type === 'anime' || type === 'tv' || type === 'channel';
}

export function pluralize(count: number, singular: string, plural?: string): string {
  return `${count} ${count === 1 ? singular : (plural ?? `${singular}s`)}`;
}

/** Deterministic hue for artwork fallbacks, derived from any stable string. */
export function hueFromString(value: string): number {
  let hash = 0;
  for (let i = 0; i < value.length; i += 1) {
    hash = (hash * 31 + value.charCodeAt(i)) | 0;
  }
  return Math.abs(hash) % 360;
}

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export function errorToMessage(error: unknown): string {
  if (!error) return 'Something went wrong.';
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  return 'Something went wrong.';
}
