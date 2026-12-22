import type { SourceType } from '@/types/api';

export interface LabeledOption {
  value: string;
  label: string;
}

export const LANGUAGES: LabeledOption[] = [
  { value: 'en', label: 'English' },
  { value: 'es', label: 'Español' },
  { value: 'fr', label: 'Français' },
  { value: 'de', label: 'Deutsch' },
  { value: 'pt', label: 'Português' },
  { value: 'it', label: 'Italiano' },
  { value: 'ja', label: '日本語' },
  { value: 'ko', label: '한국어' },
  { value: 'hi', label: 'हिन्दी' },
  { value: 'ar', label: 'العربية' },
  { value: 'ru', label: 'Русский' },
  { value: 'tr', label: 'Türkçe' },
];

/** Keep the stored value selectable even when it is not in our option list. */
export function withCurrent(options: LabeledOption[], current: string): LabeledOption[] {
  if (!current || options.some((option) => option.value === current)) return [...options];
  return [...options, { value: current, label: current }];
}

/** Mirrors `SourceType::default_preference()` in laflix-core. */
export const DEFAULT_SOURCE_PREFERENCES: SourceType[] = [
  'http',
  'hls',
  'dash',
  'magnet',
  'torrent',
  'personalMedia',
  'local',
  'external',
  'unknown',
];

export const QUALITY_OPTIONS: LabeledOption[] = [
  { value: '', label: 'None' },
  { value: '2160p', label: '2160p' },
  { value: '1080p', label: '1080p' },
  { value: '720p', label: '720p' },
  { value: '480p', label: '480p' },
  { value: '4K', label: '4K' },
];

export const MEDIA_TYPE_OPTIONS: LabeledOption[] = [
  { value: '', label: 'Any' },
  { value: 'movie', label: 'Movie' },
  { value: 'series', label: 'Series' },
  { value: 'anime', label: 'Anime' },
  { value: 'tv', label: 'TV' },
  { value: 'channel', label: 'Channel' },
  { value: 'other', label: 'Other' },
];
