import type {
  MetaDetail,
  NextEpisodeRef,
  PlaybackProgress,
  PlayRequest,
  StreamCandidate,
  SourceAvailability,
  Video,
} from '@/types/api';
import { ApiError } from '@/lib/api';
import { QUALITY_ORDER, normalizeResolution, qualityLabel } from '@/lib/utils';

/** Saved positions shorter than this are treated as "start from the beginning". */
export const RESUME_MIN_SECONDS = 30;

export type SourceSort = 'recommended' | 'resolution' | 'seeders' | 'size' | 'provider';

export const SOURCE_SORT_LABEL: Record<SourceSort, string> = {
  recommended: 'Recommended',
  resolution: 'Resolution',
  seeders: 'Seeders',
  size: 'Size',
  provider: 'Provider name',
};

export const SOURCE_SORT_OPTIONS: { value: SourceSort; label: string }[] = (
  Object.keys(SOURCE_SORT_LABEL) as SourceSort[]
).map((value) => ({ value, label: SOURCE_SORT_LABEL[value] }));

/** Display quality: prefers `quality`, falls back to `resolution`, normalised to 4K/1080p notation. */
export function qualityText(source: Pick<StreamCandidate, 'quality' | 'resolution'>): string | null {
  const raw = source.quality?.trim() || source.resolution?.trim() || null;
  if (!raw) return null;
  return qualityLabel(raw) ?? raw;
}

function resolutionSortKey(label: string): number {
  const norm = normalizeResolution(label);
  const index = norm ? QUALITY_ORDER.indexOf(norm) : -1;
  return index === -1 ? QUALITY_ORDER.length + 1 : index;
}

function resolutionRank(source: Pick<StreamCandidate, 'quality' | 'resolution'>): number {
  const norm = normalizeResolution(source.resolution) ?? normalizeResolution(source.quality);
  if (!norm) return QUALITY_ORDER.length + 1;
  const index = QUALITY_ORDER.indexOf(norm);
  return index === -1 ? QUALITY_ORDER.length : index;
}

export function uniqueQualities(sources: StreamCandidate[]): string[] {
  const found = new Set<string>();
  for (const source of sources) {
    const label = qualityText(source);
    if (label) found.add(label);
  }
  return Array.from(found).sort((a, b) => {
    const diff = resolutionSortKey(a) - resolutionSortKey(b);
    return diff !== 0 ? diff : a.localeCompare(b);
  });
}

/** Client-side quality filter + sort. The original (score) order breaks every tie. */
export function filterAndSortSources(
  sources: StreamCandidate[],
  options: { quality: string; sort: SourceSort },
): StreamCandidate[] {
  const indexed = sources.map((source, index) => ({ source, index }));
  const filtered =
    options.quality === 'all'
      ? indexed
      : indexed.filter(({ source }) => qualityText(source) === options.quality);

  filtered.sort((a, b) => {
    switch (options.sort) {
      case 'resolution': {
        const diff = resolutionRank(a.source) - resolutionRank(b.source);
        return diff !== 0 ? diff : a.index - b.index;
      }
      case 'seeders': {
        const diff = (b.source.seeders ?? -1) - (a.source.seeders ?? -1);
        return diff !== 0 ? diff : a.index - b.index;
      }
      case 'size': {
        const diff = (b.source.sizeBytes ?? -1) - (a.source.sizeBytes ?? -1);
        return diff !== 0 ? diff : a.index - b.index;
      }
      case 'provider': {
        const diff =
          a.source.providerName.localeCompare(b.source.providerName) ||
          a.source.title.localeCompare(b.source.title);
        return diff !== 0 ? diff : a.index - b.index;
      }
      case 'recommended':
      default:
        return a.index - b.index;
    }
  });

  return filtered.map(({ source }) => source);
}

/**
 * The resolver sorts by score descending, so the best match is the first source
 * that playback can actually handle and that is not marked unavailable.
 */
export function pickRecommendedSource(sources: StreamCandidate[]): StreamCandidate | null {
  return (
    sources.find((source) => source.compatibility === 'supported' && source.availability !== 'unavailable') ??
    null
  );
}

export function availabilityDisplay(availability: SourceAvailability): {
  label: string;
  dotClass: string;
  textClass: string;
  title?: string;
} {
  switch (availability) {
    case 'available':
      return { label: 'Available', dotClass: 'bg-success', textClass: 'text-success' };
    case 'unavailable':
      return { label: 'Unavailable', dotClass: 'bg-[#ff6b72]', textClass: 'text-[#ff6b72]' };
    case 'unverified':
    default:
      return {
        label: 'Unverified',
        dotClass: 'bg-copy-muted',
        textClass: 'text-copy-secondary',
        title: 'LAFLIX has not verified this remote source',
      };
  }
}

function toNextEpisodeRef(video: Video): NextEpisodeRef {
  return { videoId: video.id, season: video.season, episode: video.episode, title: video.title };
}

/**
 * Next episode: the next numbered episode in the same season, otherwise the
 * first episode of the next later season that has numbered episodes.
 */
export function findNextEpisode(videos: Video[], current: Video | null): NextEpisodeRef | null {
  if (!current || current.episode === null) return null;
  const currentSeason = current.season ?? 0;
  const currentNumber = current.episode;

  const sameSeason = videos
    .filter(
      (video) =>
        (video.season ?? 0) === currentSeason && video.episode !== null && video.episode > currentNumber,
    )
    .sort((a, b) => (a.episode ?? 0) - (b.episode ?? 0) || a.id.localeCompare(b.id))[0];
  if (sameSeason) return toNextEpisodeRef(sameSeason);

  const laterSeasons = Array.from(new Set(videos.map((video) => video.season ?? 0)))
    .filter(
      (season) =>
        season > currentSeason &&
        videos.some((video) => (video.season ?? 0) === season && video.episode !== null),
    )
    .sort((a, b) => a - b);
  const nextSeason = laterSeasons[0];
  if (nextSeason === undefined) return null;

  const firstOfNext = videos
    .filter((video) => (video.season ?? 0) === nextSeason && video.episode !== null)
    .sort((a, b) => (a.episode ?? 0) - (b.episode ?? 0) || a.id.localeCompare(b.id))[0];
  return firstOfNext ? toNextEpisodeRef(firstOfNext) : null;
}

/**
 * Saved position to offer for this playback, or null when there is nothing
 * worth resuming. Episodes only match their own saved episode id; films match
 * any unfinished progress at or past RESUME_MIN_SECONDS.
 */
export function resumePositionFor(progress: PlaybackProgress | null, episode: Video | null): number | null {
  if (!progress || progress.completed) return null;
  if (!Number.isFinite(progress.positionSeconds) || progress.positionSeconds < RESUME_MIN_SECONDS) return null;
  if (episode) return progress.episodeId === episode.id ? progress.positionSeconds : null;
  return progress.positionSeconds;
}

export function buildPlayRequest(
  media: MetaDetail,
  episode: Video | null,
  source: StreamCandidate,
  startSeconds: number,
): PlayRequest {
  return {
    source,
    mediaId: media.id,
    type: media.type,
    title: media.name,
    poster: media.poster,
    background: media.background,
    episodeId: episode?.id ?? null,
    season: episode?.season ?? null,
    episode: episode?.episode ?? null,
    episodeTitle: episode?.title ?? null,
    startPositionSeconds: startSeconds,
    nextEpisode: episode ? findNextEpisode(media.videos, episode) : null,
  };
}

/** True when the play error is the missing-mpv case the Playback settings can fix. */
export function isMpvEngineError(error: unknown): boolean {
  if (!(error instanceof ApiError)) return false;
  const code = error.code.toLowerCase();
  return /mpv|engine/.test(code) || /mpv|playback engine/.test(error.message.toLowerCase());
}
