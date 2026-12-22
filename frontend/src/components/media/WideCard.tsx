import { memo } from 'react';
import { Link } from 'react-router-dom';
import { Play, Plus, Check, Star } from 'lucide-react';
import type { MediaSummary } from '@/types/api';
import { Artwork } from './Artwork';
import { cn, formatRating, mediaYear } from '@/lib/utils';
import { useToggleWatchlist } from '@/hooks/useMediaActions';

/** Landscape card for wide rows (Trending Now, New Releases, Continue Watching fallback). */
export const WideCard = memo(function WideCard({ media, className }: { media: MediaSummary; className?: string }) {
  const toggleWatchlist = useToggleWatchlist();
  const rating = formatRating(media.imdbRating);
  const year = mediaYear(media);
  const detailHref = `/details/${media.type}/${encodeURIComponent(media.id)}`;
  const pct = media.progress ? Math.round(media.progress.percentage * 100) : null;

  return (
    <div
      className={cn(
        'group/wide relative aspect-video overflow-hidden rounded-lg bg-ink-card shadow-card ring-1 ring-white/[0.06] transition-all duration-300 ease-cinema hover:z-10 hover:shadow-lift hover:ring-white/15 md:hover:scale-[1.035] md:focus-within:scale-[1.035]',
        className,
      )}
    >
      <Artwork
        src={media.background ?? media.poster}
        alt={media.name}
        title={media.name}
        kind="backdrop"
        className="absolute inset-0 h-full w-full"
        imgClassName="md:group-hover/wide:scale-[1.05] md:group-hover/wide:brightness-[0.7]"
      />
      <div className="absolute inset-0 bg-gradient-to-t from-black/95 via-black/35 to-transparent" />

      <Link
        to={detailHref}
        data-focusable="true"
        aria-label={media.name}
        className="absolute inset-0 z-10"
      >
        <span className="sr-only">Open {media.name}</span>
      </Link>

      {rating ? (
        <span className="pointer-events-none absolute left-3 top-3 z-20 inline-flex items-center gap-1 rounded bg-black/60 px-1.5 py-1 text-[0.68rem] font-semibold leading-none text-white backdrop-blur-sm">
          <Star className="h-3 w-3 fill-warning text-warning" aria-hidden />
          {rating}
        </span>
      ) : null}

      <button
        type="button"
        aria-label={media.inWatchlist ? 'Remove from watchlist' : 'Add to watchlist'}
        aria-pressed={media.inWatchlist}
        onClick={() => toggleWatchlist.mutate({ media, next: !media.inWatchlist })}
        className="absolute right-3 top-3 z-30 inline-flex h-8 w-8 translate-y-0 items-center justify-center rounded-full border border-white/25 bg-black/55 text-white opacity-100 backdrop-blur transition-all hover:border-white hover:bg-white hover:text-ink md:opacity-0 md:group-hover/wide:opacity-100 md:group-focus-within/wide:opacity-100"
      >
        {media.inWatchlist ? <Check className="h-4 w-4" /> : <Plus className="h-4 w-4" />}
      </button>

      <div className="pointer-events-none absolute inset-x-0 bottom-0 z-20 p-3.5 sm:p-4">
        <div className="flex items-end justify-between gap-3">
          <div className="min-w-0">
            <h3 className="line-clamp-1 font-display text-[0.98rem] font-bold leading-tight text-white sm:text-[1.05rem]">
              {media.name}
            </h3>
            <p className="mt-1 line-clamp-1 text-[0.74rem] font-medium text-white/70">
              {[year, media.genres.slice(0, 2).join(' · ') || media.type].filter(Boolean).join(' · ')}
            </p>
          </div>
          <span className="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-white text-ink shadow-lg transition-transform duration-200 md:scale-90 md:opacity-0 md:group-hover/wide:scale-100 md:group-hover/wide:opacity-100 md:group-focus-within/wide:opacity-100">
            <Play className="ml-0.5 h-4 w-4 fill-current" aria-hidden />
          </span>
        </div>
      </div>

      {media.progress ? (
        <div className="absolute inset-x-0 bottom-0 z-30 h-[3px] bg-white/20">
          <div className="h-full bg-brand" style={{ width: `${Math.max(3, Math.min(100, pct ?? 0))}%` }} />
        </div>
      ) : null}
    </div>
  );
});
