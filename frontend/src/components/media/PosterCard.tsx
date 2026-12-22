import { memo } from 'react';
import { Link } from 'react-router-dom';
import { Check, Info, Play, Plus, Star, X } from 'lucide-react';
import type { MediaSummary } from '@/types/api';
import { Artwork } from './Artwork';
import { formatMinutes, formatRating, formatRuntime, mediaYear, cn } from '@/lib/utils';
import { useToggleWatchlist } from '@/hooks/useMediaActions';
import { useUiStore } from '@/stores/uiStore';

/**
 * Premium poster card used in rows, grids and search results.
 * Hover/focus reveals quick actions; progress and watched state stay visible.
 * All interactive controls are keyboard reachable and TV-focus aware.
 */
export const PosterCard = memo(function PosterCard({
  media,
  className,
  showTitle = true,
  eager = false,
  onRemove,
  removeLabel,
}: {
  media: MediaSummary;
  className?: string;
  showTitle?: boolean;
  eager?: boolean;
  onRemove?: () => void;
  removeLabel?: string;
}) {
  const toggleWatchlist = useToggleWatchlist();
  const showTitles = useUiStore((s) => s.showTitlesOnCards);
  const rating = formatRating(media.imdbRating);
  const year = mediaYear(media);
  const runtime = formatRuntime(media.runtime);
  const pct = media.progress ? Math.round(media.progress.percentage * 100) : null;
  const detailHref = `/details/${media.type}/${encodeURIComponent(media.id)}`;
  const hasRemove = typeof onRemove === 'function';
  const removeAriaLabel = removeLabel ?? 'Remove';

  return (
    <div className={cn('group/card relative min-w-0', className)}>
      <div className="relative transition-transform duration-300 ease-cinema will-change-transform md:group-hover/card:z-20 md:group-hover/card:scale-[1.055] md:group-focus-within/card:z-20 md:group-focus-within/card:scale-[1.055] md:group-hover/card:shadow-lift">
        <Link
          to={detailHref}
          data-focusable="true"
          aria-label={`${media.name}${year ? ` (${year})` : ''}`}
          className="relative block aspect-[2/3] overflow-hidden rounded-lg bg-ink-card shadow-card ring-1 ring-white/[0.06] transition-shadow duration-300 group-hover/card:ring-white/15"
        >
          <Artwork
            src={media.poster ?? media.background}
            alt={media.name}
            title={media.name}
            kind="poster"
            eager={eager}
            className="h-full w-full"
            imgClassName="md:group-hover/card:scale-[1.04] md:group-hover/card:brightness-[0.72]"
          />
          {/* Static badges */}
          {rating ? (
            <span className="absolute left-2 top-2 inline-flex items-center gap-1 rounded bg-black/65 px-1.5 py-1 text-[0.68rem] font-semibold leading-none text-white backdrop-blur-sm">
              <Star className="h-3 w-3 fill-warning text-warning" aria-hidden />
              {rating}
            </span>
          ) : null}
          {media.watched ? (
            <span
              className={cn(
                'absolute top-2 inline-flex h-6 w-6 items-center justify-center rounded-full bg-success/90 text-ink shadow',
                hasRemove ? 'right-11' : 'right-2',
              )}
              title="Watched"
            >
              <Check className="h-3.5 w-3.5" strokeWidth={3} aria-hidden />
            </span>
          ) : null}

          {/* Hover / focus overlay */}
          <div className="pointer-events-none absolute inset-0 flex flex-col justify-between bg-gradient-to-t from-black/95 via-black/20 to-black/45 opacity-0 transition-opacity duration-300 group-hover/card:opacity-100 group-focus-within/card:opacity-100">
            <div className={cn('flex justify-end p-2', hasRemove && 'pr-11')}>
              <button
                type="button"
                aria-label={media.inWatchlist ? 'Remove from watchlist' : 'Add to watchlist'}
                aria-pressed={media.inWatchlist}
                onClick={(event) => {
                  event.preventDefault();
                  event.stopPropagation();
                  toggleWatchlist.mutate({ media, next: !media.inWatchlist });
                }}
                className="pointer-events-auto inline-flex h-8 w-8 items-center justify-center rounded-full border border-white/25 bg-black/55 text-white backdrop-blur transition-colors hover:border-white hover:bg-white hover:text-ink"
              >
                {media.inWatchlist ? <Check className="h-4 w-4" /> : <Plus className="h-4 w-4" />}
              </button>
            </div>
            <div className="flex flex-1 items-center justify-center">
              <span className="inline-flex h-12 w-12 items-center justify-center rounded-full bg-white text-ink shadow-lift transition-transform duration-200 group-hover/card:scale-105">
                <Play className="ml-0.5 h-5 w-5 fill-current" aria-hidden />
              </span>
            </div>
            <div className="space-y-1 p-2.5 text-left">
              {media.genres.length > 0 ? (
                <div className="flex flex-wrap gap-1">
                  {media.genres.slice(0, 2).map((g) => (
                    <span key={g} className="rounded bg-white/15 px-1.5 py-0.5 text-[0.62rem] font-semibold uppercase tracking-wide text-white">
                      {g}
                    </span>
                  ))}
                </div>
              ) : null}
              <p className="text-[0.7rem] font-medium text-white/75">
                {[year, runtime ? formatMinutes(Number(runtime)) || runtime : null].filter(Boolean).join(' · ') || media.type}
              </p>
            </div>
          </div>

          {/* Progress bar */}
          {media.progress && !media.progress.percentage ? null : media.progress ? (
            <div className="absolute inset-x-0 bottom-0 h-[3px] bg-white/20">
              <div className="h-full bg-brand" style={{ width: `${Math.max(3, Math.min(100, (pct ?? 0)))}%` }} />
            </div>
          ) : null}
        </Link>

        {hasRemove ? (
          <button
            type="button"
            data-focusable="true"
            aria-label={removeAriaLabel}
            title={removeAriaLabel}
            onClick={(event) => {
              event.preventDefault();
              event.stopPropagation();
              onRemove?.();
            }}
            className="absolute right-2 top-2 z-30 inline-flex h-7 w-7 items-center justify-center rounded-full border border-white/20 bg-black/60 text-white opacity-0 shadow backdrop-blur-md transition-[opacity,background-color,color] duration-200 hover:bg-white hover:text-ink focus-visible:opacity-100 group-hover/card:opacity-100 group-focus-within/card:opacity-100 [@media(hover:none)]:opacity-100 [[data-tv='true']_&]:opacity-100"
          >
            <X className="h-3.5 w-3.5" aria-hidden />
          </button>
        ) : null}

        {/* Info affordance — sits outside the link, appears on hover */}
        <Link
          to={detailHref}
          tabIndex={-1}
          aria-hidden="true"
          className="pointer-events-none absolute bottom-2 right-2 inline-flex h-8 w-8 translate-y-1 items-center justify-center rounded-full border border-white/25 bg-black/55 text-white opacity-0 backdrop-blur transition-all duration-200 group-hover/card:pointer-events-auto group-hover/card:translate-y-0 group-hover/card:opacity-100"
        >
          <Info className="h-4 w-4" />
        </Link>
      </div>

      {showTitle && showTitles ? (
        <div className="mt-2 min-w-0 px-0.5">
          <Link
            to={detailHref}
            tabIndex={-1}
            className="block truncate text-[0.86rem] font-semibold leading-tight text-white/95 transition-colors hover:text-white"
            title={media.name}
          >
            {media.name}
          </Link>
          <p className="mt-0.5 flex items-center gap-1.5 truncate text-[0.74rem] text-copy-muted">
            {year ? <span>{year}</span> : null}
            {year && media.genres.length > 0 ? <span aria-hidden>·</span> : null}
            {media.genres.length > 0 ? <span className="truncate">{media.genres[0]}</span> : null}
            {media.progress ? (
              <>
                <span aria-hidden>·</span>
                <span className="text-white/70">{pct}%</span>
              </>
            ) : null}
          </p>
        </div>
      ) : null}
    </div>
  );
});
