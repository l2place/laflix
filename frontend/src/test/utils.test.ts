import { describe, expect, it } from 'vitest';
import {
  cn,
  extractMinutes,
  formatBytes,
  formatMinutes,
  formatRating,
  formatRuntime,
  formatSeconds,
  hueFromString,
  isValidHttpUrl,
  mediaRefFrom,
  normalizeResolution,
  pluralize,
  qualityLabel,
  truncateMiddle,
} from '@/lib/utils';
import type { MediaSummary } from '@/types/api';

const media: MediaSummary = {
  id: 'tt0816692',
  type: 'movie',
  name: 'Interstellar',
  poster: 'https://images.metahub.space/poster/medium/tt0816692/img',
  background: null,
  logo: null,
  year: '2014',
  releaseInfo: '2014',
  imdbRating: 8.7,
  genres: ['Adventure', 'Sci-Fi'],
  description: 'A team of explorers travels through a wormhole.',
  runtime: '169 min',
  addonId: 'com.linvo.cinemeta',
  catalogId: 'top',
  inWatchlist: false,
  isFavorite: false,
  watched: false,
  progress: null,
};

describe('formatting helpers', () => {
  it('formats byte sizes across units', () => {
    expect(formatBytes(null)).toBe('—');
    expect(formatBytes(0)).toBe('—');
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(1024)).toBe('1.0 KB');
    expect(formatBytes(1536)).toBe('1.5 KB');
    expect(formatBytes(859 * 1024 * 1024)).toBe('859 MB');
    expect(formatBytes(1.5 * 1024 ** 3)).toBe('1.5 GB');
    expect(formatBytes(2 * 1024 ** 4)).toBe('2.0 TB');
  });

  it('formats playback positions', () => {
    expect(formatSeconds(0)).toBe('0:00');
    expect(formatSeconds(-5)).toBe('0:00');
    expect(formatSeconds(Number.NaN)).toBe('0:00');
    expect(formatSeconds(65)).toBe('1:05');
    expect(formatSeconds(3661)).toBe('1:01:01');
    expect(formatSeconds(45, { compact: true })).toBe('45s');
  });

  it('formats ratings and runtimes', () => {
    expect(formatRating(8.7)).toBe('8.7');
    expect(formatRating(0)).toBeNull();
    expect(formatRating(null)).toBeNull();
    expect(extractMinutes('169 min')).toBe(169);
    expect(formatRuntime('169 min')).toBe('2h 49m');
    expect(formatRuntime('45 min')).toBe('45m');
    expect(formatRuntime('120 min')).toBe('2h');
    expect(formatMinutes(0)).toBe('');
    expect(formatRuntime('unknown')).toBe('unknown');
  });

  it('normalizes resolutions and quality labels', () => {
    expect(normalizeResolution('4K')).toBe('2160p');
    expect(normalizeResolution('UHD')).toBe('2160p');
    expect(normalizeResolution('1080p')).toBe('1080p');
    expect(normalizeResolution('720P')).toBe('720p');
    expect(normalizeResolution('1080')).toBe('1080p');
    expect(normalizeResolution('remux')).toBeNull();
    expect(qualityLabel('2160p')).toBe('4K');
    expect(qualityLabel('1080p')).toBe('1080p');
  });

  it('builds media refs from cards', () => {
    expect(mediaRefFrom(media)).toEqual({
      mediaId: 'tt0816692',
      type: 'movie',
      name: 'Interstellar',
      poster: media.poster,
      year: '2014',
      addonId: 'com.linvo.cinemeta',
    });
  });

  it('misc helpers behave deterministically', () => {
    expect(hueFromString('Interstellar')).toBe(hueFromString('Interstellar'));
    expect(hueFromString('Interstellar')).not.toBe(hueFromString('Dune'));
    expect(hueFromString('x')).toBeGreaterThanOrEqual(0);
    expect(isValidHttpUrl('https://example.test/a')).toBe(true);
    expect(isValidHttpUrl('magnet:?xt=urn:btih:abc')).toBe(false);
    expect(isValidHttpUrl('javascript:alert(1)')).toBe(false);
    expect(pluralize(1, 'source')).toBe('1 source');
    expect(pluralize(3, 'source')).toBe('3 sources');
    expect(truncateMiddle('short', 10)).toBe('short');
    expect(truncateMiddle('abcdefghijklmnopqrstuvwxyz', 10)).toBe('abcd…wxyz');
    expect(cn('px-2', false && 'hidden', 'px-4')).toBe('px-4');
  });
});
