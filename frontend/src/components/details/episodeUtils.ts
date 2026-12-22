import type { PlaybackProgress, Video } from '@/types/api';

export interface SeasonGroup {
  season: number;
  label: string;
  episodes: Video[];
}

/** A title is episodic when at least one video carries a season or episode number. */
export function isEpisodic(media: { videos: Video[] }): boolean {
  return media.videos.some((video) => video.season !== null || video.episode !== null);
}

export function seasonOf(video: Pick<Video, 'season'>): number {
  return video.season ?? 0;
}

function pad2(value: number): string {
  return String(value).padStart(2, '0');
}

/** `S01E02`, `S00E01` for specials, or the partial code when only one half exists. */
export function episodeCode(season: number | null, episode: number | null): string | null {
  if (season === null && episode === null) return null;
  if (episode === null) return `S${pad2(season ?? 0)}`;
  if (season === null) return `E${pad2(episode)}`;
  return `S${pad2(season)}E${pad2(episode)}`;
}

export function seasonLabel(season: number): string {
  return season === 0 ? 'Specials' : `Season ${season}`;
}

export function episodeLabel(
  season: number | null,
  episode: number | null,
  title: string | null | undefined,
): string | null {
  const code = episodeCode(season, episode);
  const clean = title?.trim();
  if (code && clean) return `${code} · ${clean}`;
  return code ?? clean ?? null;
}

/**
 * Groups videos into seasons: regular seasons ascending, then Specials
 * (season 0) last. Episodes inside a season sort by number then id.
 */
export function groupEpisodes(videos: Video[]): SeasonGroup[] {
  const buckets = new Map<number, Video[]>();
  for (const video of videos) {
    if (video.season === null && video.episode === null) continue;
    const season = seasonOf(video);
    const bucket = buckets.get(season);
    if (bucket) bucket.push(video);
    else buckets.set(season, [video]);
  }
  const seasons = Array.from(buckets.keys()).sort((a, b) => {
    if (a === b) return 0;
    if (a === 0) return 1;
    if (b === 0) return -1;
    return a - b;
  });
  return seasons.map((season) => ({
    season,
    label: seasonLabel(season),
    episodes: (buckets.get(season) ?? [])
      .slice()
      .sort((a, b) => (a.episode ?? 0) - (b.episode ?? 0) || a.id.localeCompare(b.id)),
  }));
}

/**
 * Default season: the one holding the saved progress episode, otherwise the
 * first non-special season with episodes, otherwise the first group available.
 */
export function defaultSeasonFor(groups: SeasonGroup[], progress: PlaybackProgress | null): number | null {
  if (groups.length === 0) return null;
  if (progress?.episodeId) {
    const saved = groups.find((group) => group.episodes.some((episode) => episode.id === progress.episodeId));
    if (saved) return saved.season;
  }
  const regular = groups.find((group) => group.season !== 0 && group.episodes.length > 0);
  return (regular ?? groups[0])?.season ?? null;
}

/** Watch percentage (0–100) derived from seconds; completed items read 100. */
export function progressPercent(
  progress: Pick<PlaybackProgress, 'positionSeconds' | 'durationSeconds' | 'completed'> | null | undefined,
): number | null {
  if (!progress) return null;
  if (progress.completed) return 100;
  if (!Number.isFinite(progress.durationSeconds) || progress.durationSeconds <= 0) return 0;
  const ratio = progress.positionSeconds / progress.durationSeconds;
  return Math.max(0, Math.min(100, Math.round(ratio * 100)));
}

export function mediaTypeLabel(type: string): string {
  switch (type) {
    case 'movie':
      return 'Movie';
    case 'series':
      return 'Series';
    case 'anime':
      return 'Anime';
    case 'tv':
      return 'TV';
    case 'channel':
      return 'Channel';
    default:
      return 'Title';
  }
}
