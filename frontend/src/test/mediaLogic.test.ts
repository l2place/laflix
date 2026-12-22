import { describe, expect, it } from 'vitest';
import type { MediaSummary, MetaDetail, PlaybackProgress, StreamCandidate, Video } from '@/types/api';
import {
  availabilityDisplay,
  buildPlayRequest,
  filterAndSortSources,
  findNextEpisode,
  pickRecommendedSource,
  qualityText,
  resumePositionFor,
  uniqueQualities,
} from '@/components/sources/sourceUtils';
import {
  defaultSeasonFor,
  episodeCode,
  episodeLabel,
  groupEpisodes,
  isEpisodic,
  mediaTypeLabel,
  progressPercent,
  seasonLabel,
} from '@/components/details/episodeUtils';

function candidate(overrides: Partial<StreamCandidate>): StreamCandidate {
  return {
    id: overrides.id ?? 'src-1',
    providerId: 'prov-1',
    providerName: 'Test Provider',
    addonId: null,
    title: 'Source',
    description: null,
    sourceType: 'http',
    url: 'https://example.test/video.mp4',
    infoHash: null,
    quality: null,
    resolution: null,
    videoCodec: null,
    audioCodec: null,
    language: null,
    sizeBytes: null,
    sizeText: null,
    seeders: null,
    subtitles: [],
    availability: 'unverified',
    compatibility: 'supported',
    compatibilityNote: null,
    score: 0,
    behaviorHints: { filename: null, bingeGroup: null, videoSize: null, videoHash: null },
    ...overrides,
  };
}

function video(id: string, season: number | null, episode: number | null, title = id): Video {
  return { id, title, season, episode, released: null, overview: null, thumbnail: null, rating: null };
}

function progress(overrides: Partial<PlaybackProgress> = {}): PlaybackProgress {
  return {
    mediaId: 'tt0944947',
    mediaType: 'series',
    title: 'Game of Thrones',
    poster: null,
    year: null,
    addonId: null,
    episodeId: null,
    season: null,
    episode: null,
    episodeTitle: null,
    positionSeconds: 600,
    durationSeconds: 3600,
    completed: false,
    updatedAt: new Date().toISOString(),
    ...overrides,
  };
}

const baseSummary: MediaSummary = {
  id: 'tt0944947',
  type: 'series',
  name: 'Game of Thrones',
  poster: null,
  background: null,
  logo: null,
  year: '2011',
  releaseInfo: '2011–2019',
  imdbRating: 9.2,
  genres: ['Drama', 'Fantasy'],
  description: null,
  runtime: '57 min',
  addonId: 'com.linvo.cinemeta',
  catalogId: 'top',
  inWatchlist: false,
  isFavorite: false,
  watched: false,
  progress: null,
};

const videos: Video[] = [
  video('ep101', 1, 1, 'Winter Is Coming'),
  video('ep102', 1, 2, 'The Kingsroad'),
  video('ep0', 0, 1, 'Special'),
  video('ep201', 2, 1, 'The North Remembers'),
];

const meta: MetaDetail = {
  ...baseSummary,
  cast: [],
  director: [],
  writer: [],
  country: null,
  awards: null,
  website: null,
  videos,
  similar: [],
  trailerYoutubeIds: [],
  sources: [],
};

describe('source helpers', () => {
  it('picks the recommended source as the first playable, available one', () => {
    const sources = [
      candidate({ id: 'a', compatibility: 'unavailable' }),
      candidate({ id: 'b', availability: 'unavailable' }),
      candidate({ id: 'c', providerName: 'Beta', quality: '1080p' }),
      candidate({ id: 'd' }),
    ];
    expect(pickRecommendedSource(sources)?.id).toBe('c');
    expect(pickRecommendedSource([])).toBeNull();
    expect(pickRecommendedSource([candidate({ id: 'x', compatibility: 'unknown' })])).toBeNull();
  });

  it('filters by quality and sorts deterministically', () => {
    const sources = [
      candidate({ id: 'a', quality: '720p', providerName: 'Zed', seeders: 5, sizeBytes: 500 }),
      candidate({ id: 'b', quality: '1080p', providerName: 'Alpha', seeders: 50, sizeBytes: 900 }),
      candidate({ id: 'c', quality: '1080p', providerName: 'Mid', seeders: 10, sizeBytes: 2000 }),
      candidate({ id: 'd', quality: '4K', providerName: 'Alpha', seeders: 99, sizeBytes: 4000 }),
    ];
    expect(uniqueQualities(sources)).toEqual(['4K', '1080p', '720p']);
    expect(filterAndSortSources(sources, { quality: '1080p', sort: 'recommended' }).map((s) => s.id)).toEqual(['b', 'c']);
    expect(filterAndSortSources(sources, { quality: 'all', sort: 'seeders' }).map((s) => s.id)).toEqual(['d', 'b', 'c', 'a']);
    expect(filterAndSortSources(sources, { quality: 'all', sort: 'size' }).map((s) => s.id)).toEqual(['d', 'c', 'b', 'a']);
    expect(filterAndSortSources(sources, { quality: 'all', sort: 'resolution' }).map((s) => s.id)).toEqual(['d', 'b', 'c', 'a']);
    expect(filterAndSortSources(sources, { quality: 'all', sort: 'provider' }).map((s) => s.id)).toEqual(['b', 'd', 'c', 'a']);
    expect(qualityText(candidate({ quality: '4K' }))).toBe('4K');
    expect(qualityText(candidate({ resolution: '1080p' }))).toBe('1080p');
  });

  it('describes availability honestly', () => {
    expect(availabilityDisplay('available').label).toBe('Available');
    expect(availabilityDisplay('unavailable').label).toBe('Unavailable');
    const unverified = availabilityDisplay('unverified');
    expect(unverified.label).toBe('Unverified');
    expect(unverified.title).toMatch(/not verified/i);
  });

  it('finds the next episode across seasons and skips specials-only gaps', () => {
    expect(findNextEpisode(videos, videos[0]!)?.videoId).toBe('ep102');
    expect(findNextEpisode(videos, videos[1]!)?.videoId).toBe('ep201');
    expect(findNextEpisode(videos, videos[3]!)).toBeNull();
    expect(findNextEpisode(videos, null)).toBeNull();
    // A special (season 0) rolls forward to the first regular episode.
    expect(findNextEpisode(videos, videos[2]!)?.videoId).toBe('ep101');
  });

  it('offers resume only for unfinished progress at/after 30s and matching episodes', () => {
    const ep = videos[0]!;
    expect(resumePositionFor(progress(), null)).toBe(600);
    expect(resumePositionFor(progress({ positionSeconds: 12 }), null)).toBeNull();
    expect(resumePositionFor(progress({ completed: true }), null)).toBeNull();
    expect(resumePositionFor(progress({ episodeId: 'ep101' }), ep)).toBe(600);
    expect(resumePositionFor(progress({ episodeId: 'ep102' }), ep)).toBeNull();
    expect(resumePositionFor(null, ep)).toBeNull();
  });

  it('builds a play request with episode context and next episode', () => {
    const ep = videos[0]!;
    const source = candidate({ id: 'pick' });
    const req = buildPlayRequest(meta, ep, source, 600);
    expect(req).toMatchObject({
      mediaId: 'tt0944947',
      type: 'series',
      title: 'Game of Thrones',
      episodeId: 'ep101',
      season: 1,
      episode: 1,
      episodeTitle: 'Winter Is Coming',
      startPositionSeconds: 600,
    });
    expect(req.nextEpisode).toEqual({ videoId: 'ep102', season: 1, episode: 2, title: 'The Kingsroad' });
    expect(req.source).toBe(source);

    const movieReq = buildPlayRequest(meta, null, source, 0);
    expect(movieReq.episodeId).toBeNull();
    expect(movieReq.nextEpisode).toBeNull();
  });
});

describe('episode helpers', () => {
  it('groups seasons with Specials last and sorts episodes', () => {
    const groups = groupEpisodes([...videos].reverse());
    expect(groups.map((g) => g.season)).toEqual([1, 2, 0]);
    expect(groups[0]!.episodes.map((e) => e.id)).toEqual(['ep101', 'ep102']);
    expect(groups[2]!.label).toBe('Specials');
    expect(groups[0]!.label).toBe('Season 1');
    expect(seasonLabel(0)).toBe('Specials');
    expect(seasonLabel(3)).toBe('Season 3');
  });

  it('picks the default season from saved progress, then the first regular season', () => {
    const groups = groupEpisodes(videos);
    expect(defaultSeasonFor(groups, progress({ episodeId: 'ep201' }))).toBe(2);
    expect(defaultSeasonFor(groups, progress({ episodeId: 'missing' }))).toBe(1);
    expect(defaultSeasonFor(groups, null)).toBe(1);
    expect(defaultSeasonFor(groupEpisodes([video('sp', 0, 1)]), null)).toBe(0);
    expect(defaultSeasonFor([], null)).toBeNull();
  });

  it('formats episode codes and labels', () => {
    expect(episodeCode(1, 2)).toBe('S01E02');
    expect(episodeCode(null, null)).toBeNull();
    expect(episodeLabel(1, 2, 'The Kingsroad')).toBe('S01E02 · The Kingsroad');
    expect(episodeLabel(1, 2, null)).toBe('S01E02');
    expect(episodeLabel(null, null, 'Special')).toBe('Special');
    expect(isEpisodic(meta)).toBe(true);
    expect(isEpisodic({ videos: [] })).toBe(false);
    expect(mediaTypeLabel('series')).toBe('Series');
    expect(mediaTypeLabel('anime')).toBe('Anime');
    expect(mediaTypeLabel('mystery')).toBe('Title');
  });

  it('computes progress percentages defensively', () => {
    expect(progressPercent(null)).toBeNull();
    expect(progressPercent({ positionSeconds: 1800, durationSeconds: 3600, completed: false })).toBe(50);
    expect(progressPercent({ positionSeconds: 10, durationSeconds: 0, completed: false })).toBe(0);
    expect(progressPercent({ positionSeconds: 10, durationSeconds: 3600, completed: true })).toBe(100);
    expect(progressPercent({ positionSeconds: 9999, durationSeconds: 3600, completed: false })).toBe(100);
  });
});
