import { Calendar, Check, Play, Star } from 'lucide-react';
import type { PlaybackProgress, Video } from '@/types/api';
import { Artwork } from '@/components/media/Artwork';
import { Tabs } from '@/components/ui/Tabs';
import { cn, formatRating, formatSeconds } from '@/lib/utils';
import { episodeCode, progressPercent, type SeasonGroup } from './episodeUtils';

function formatReleaseDate(value: string): string {
  const [year, month, day] = value.slice(0, 10).split('-').map(Number);
  if (year && month && day) {
    const date = new Date(year, month - 1, day);
    if (!Number.isNaN(date.getTime())) {
      return date.toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
    }
  }
  return value;
}

export function EpisodeList({
  groups,
  currentGroup,
  selectedEpisodeId,
  progress,
  poster,
  onSelectSeason,
  onPlayEpisode,
}: {
  groups: SeasonGroup[];
  currentGroup: SeasonGroup;
  selectedEpisodeId: string | null;
  progress: PlaybackProgress | null;
  poster: string | null;
  onSelectSeason: (season: number) => void;
  onPlayEpisode: (video: Video) => void;
}) {
  return (
    <section aria-label="Episodes" className="space-y-4">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
        <div>
          <p className="eyebrow">Episodes</p>
          <h2 className="mt-1 font-display text-xl font-bold tracking-[-0.01em] text-white sm:text-2xl">
            {currentGroup.label}
            <span className="ml-2 text-sm font-medium text-copy-muted">
              {currentGroup.episodes.length}{' '}
              {currentGroup.episodes.length === 1 ? 'episode' : 'episodes'}
            </span>
          </h2>
        </div>
        {groups.length > 1 ? (
          <Tabs
            variant="pill"
            value={String(currentGroup.season)}
            onChange={(value) => onSelectSeason(Number(value))}
            items={groups.map((group) => ({
              value: String(group.season),
              label: group.label,
              count: group.episodes.length,
            }))}
          />
        ) : null}
      </div>

      <div className="space-y-2.5" role="list" aria-label={`${currentGroup.label} episodes`}>
        {currentGroup.episodes.map((video) => {
          const isCurrent = Boolean(progress?.episodeId) && progress?.episodeId === video.id;
          const pct = isCurrent && progress ? progressPercent(progress) : null;
          const code = episodeCode(video.season, video.episode);
          const rating = formatRating(video.rating);
          const released = video.released ? formatReleaseDate(video.released) : null;
          const active = video.id === selectedEpisodeId;

          return (
            <div role="listitem" key={video.id}>
              <button
                type="button"
                data-focusable="true"
                onClick={() => onPlayEpisode(video)}
                aria-label={`Play ${code ? `${code} ` : ''}${video.title}`}
                className={cn(
                  'group/ep relative flex w-full items-start gap-3 overflow-hidden rounded-xl border p-2.5 text-left transition-all duration-200 sm:gap-4 sm:p-3',
                  active
                    ? 'border-white/20 bg-white/[0.06]'
                    : 'border-white/[0.06] bg-white/[0.02] hover:border-white/15 hover:bg-white/[0.05]',
                )}
              >
                <div className="relative aspect-video w-32 shrink-0 overflow-hidden rounded-lg bg-ink-card ring-1 ring-white/[0.06] sm:w-44">
                  <Artwork
                    src={video.thumbnail ?? poster}
                    alt={video.title}
                    title={video.title}
                    kind="backdrop"
                    className="h-full w-full"
                    imgClassName="transition-transform duration-500 group-hover/ep:scale-[1.04]"
                  />
                  <span className="absolute inset-0 flex items-center justify-center bg-black/35 opacity-100 transition-opacity sm:opacity-0 sm:group-hover/ep:opacity-100 sm:group-focus-visible/ep:opacity-100">
                    <span className="inline-flex h-9 w-9 items-center justify-center rounded-full bg-white text-ink shadow-lift">
                      <Play className="ml-0.5 h-4 w-4 fill-current" aria-hidden />
                    </span>
                  </span>
                </div>

                <div className="min-w-0 flex-1 py-0.5">
                  <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-[0.68rem] font-semibold uppercase tracking-[0.12em] text-copy-muted">
                    {code ? <span className="text-white/85">{code}</span> : null}
                    {active ? (
                      <span className="rounded bg-brand/20 px-1.5 py-0.5 text-[0.6rem] tracking-[0.1em] text-[#ff8b90]">
                        Selected
                      </span>
                    ) : null}
                    {isCurrent && progress && !progress.completed ? (
                      <span className="normal-case tracking-normal text-[#ff8b90]">
                        Resume {formatSeconds(progress.positionSeconds)}
                      </span>
                    ) : null}
                    {isCurrent && progress?.completed ? (
                      <span className="inline-flex items-center gap-1 normal-case tracking-normal text-success">
                        <Check className="h-3 w-3" aria-hidden /> Watched
                      </span>
                    ) : null}
                  </div>

                  <h3 className="mt-1 line-clamp-1 text-[0.95rem] font-semibold text-white sm:text-base">
                    {video.title}
                  </h3>
                  {video.overview ? (
                    <p className="mt-1 line-clamp-2 text-[0.8rem] leading-relaxed text-copy-secondary sm:text-[0.84rem]">
                      {video.overview}
                    </p>
                  ) : null}

                  <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-[0.72rem] text-copy-muted">
                    {rating ? (
                      <span className="inline-flex items-center gap-1 font-medium text-white/80">
                        <Star className="h-3 w-3 fill-warning text-warning" aria-hidden />
                        {rating}
                      </span>
                    ) : null}
                    {released ? (
                      <span className="inline-flex items-center gap-1">
                        <Calendar className="h-3 w-3" aria-hidden />
                        {released}
                      </span>
                    ) : null}
                    {pct !== null ? (
                      <span className="tabular-nums">{pct}% watched</span>
                    ) : null}
                  </div>
                </div>

                <span className="hidden h-10 w-10 shrink-0 items-center justify-center self-center rounded-full border border-white/15 bg-white/[0.06] text-white transition-colors group-hover/ep:border-white group-hover/ep:bg-white group-hover/ep:text-ink md:inline-flex">
                  <Play className="ml-0.5 h-4 w-4 fill-current" aria-hidden />
                </span>

                {pct !== null ? (
                  <div className="absolute inset-x-0 bottom-0 h-[3px] bg-white/10">
                    <div
                      className="h-full bg-brand"
                      style={{ width: `${pct > 0 ? Math.max(3, pct) : 0}%` }}
                    />
                  </div>
                ) : null}
              </button>
            </div>
          );
        })}
      </div>
    </section>
  );
}
