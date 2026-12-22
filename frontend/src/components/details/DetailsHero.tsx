import { useEffect, useState, type ReactNode } from 'react';
import {
  Bookmark,
  Check,
  CheckCircle2,
  Heart,
  Layers,
  ListPlus,
  Play,
  Share2,
  Star,
} from 'lucide-react';
import type { MetaDetail, PlaybackProgress } from '@/types/api';
import { Artwork } from '@/components/media/Artwork';
import { Button } from '@/components/ui/Button';
import { cn, formatRating, formatRuntime, formatSeconds, mediaYear } from '@/lib/utils';
import { mediaTypeLabel, progressPercent } from './episodeUtils';

export interface DetailsHeroProps {
  media: MetaDetail;
  progress: PlaybackProgress | null;
  inWatchlist: boolean;
  isFavorite: boolean;
  watched: boolean;
  watchlistPending: boolean;
  favoritePending: boolean;
  watchedPending: boolean;
  onPlay: () => void;
  onSelectSource: () => void;
  onToggleWatchlist: () => void;
  onToggleFavorite: () => void;
  onMarkWatched: () => void;
  onShare: () => void;
  onOpenCollection: () => void;
}

function Dot() {
  return <span className="h-1 w-1 rounded-full bg-white/35" aria-hidden="true" />;
}

function IconAction({
  label,
  active,
  pressed,
  disabled,
  onClick,
  children,
}: {
  label: string;
  active?: boolean;
  pressed?: boolean;
  disabled?: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <Button
      variant="ghost"
      size="icon"
      aria-label={label}
      title={label}
      aria-pressed={pressed}
      disabled={disabled}
      onClick={onClick}
      className={cn(
        'h-11 w-11 border backdrop-blur transition-all disabled:opacity-100 sm:h-12 sm:w-12',
        active
          ? 'border-white bg-white text-ink hover:bg-white/85 hover:text-ink'
          : 'border-white/20 bg-black/35 text-white hover:bg-white/15 hover:text-white disabled:opacity-50',
      )}
    >
      {children}
    </Button>
  );
}

export function DetailsHero({
  media,
  progress,
  inWatchlist,
  isFavorite,
  watched,
  watchlistPending,
  favoritePending,
  watchedPending,
  onPlay,
  onSelectSource,
  onToggleWatchlist,
  onToggleFavorite,
  onMarkWatched,
  onShare,
  onOpenCollection,
}: DetailsHeroProps) {
  const backdropSrc = media.background ?? media.poster;
  const [bgFailed, setBgFailed] = useState(false);
  const [logoFailed, setLogoFailed] = useState(false);

  useEffect(() => {
    setBgFailed(false);
  }, [backdropSrc]);

  useEffect(() => {
    setLogoFailed(false);
  }, [media.logo]);

  const year = mediaYear(media);
  const rating = formatRating(media.imdbRating);
  const runtime = formatRuntime(media.runtime);
  const release = media.releaseInfo?.trim() || null;
  const showLogo = Boolean(media.logo) && !logoFailed;
  const pct = progress ? progressPercent(progress) : null;

  const parts: { key: string; node: ReactNode }[] = [];
  if (year) parts.push({ key: 'year', node: <span>{year}</span> });
  if (rating) {
    parts.push({
      key: 'rating',
      node: (
        <span className="inline-flex items-center gap-1 font-semibold text-white">
          <Star className="h-3.5 w-3.5 fill-warning text-warning" aria-hidden />
          {rating}
        </span>
      ),
    });
  }
  if (runtime) parts.push({ key: 'runtime', node: <span>{runtime}</span> });
  parts.push({ key: 'type', node: <span>{mediaTypeLabel(media.type)}</span> });
  if (release && release !== year) parts.push({ key: 'release', node: <span>{release}</span> });

  return (
    <header className="relative isolate w-full overflow-hidden">
      {/* Cinematic backdrop */}
      <div className="absolute inset-0 -z-10" aria-hidden="true">
        {backdropSrc && !bgFailed ? (
          <img
            src={backdropSrc}
            alt=""
            onError={() => setBgFailed(true)}
            draggable={false}
            className="h-full w-full object-cover object-[center_22%]"
          />
        ) : (
          <div className="h-full w-full scale-110 blur-2xl">
            <Artwork
              src={media.poster}
              alt=""
              title={media.name}
              kind="backdrop"
              className="h-full w-full"
            />
          </div>
        )}
        <div className="absolute inset-0 bg-gradient-to-t from-ink via-ink/60 to-ink/20" />
        <div className="cinema-fade-left absolute inset-0 hidden sm:block" />
        <div className="cinema-fade-bottom absolute inset-x-0 bottom-0 h-56" />
        <div className="absolute inset-x-0 top-0 h-36 bg-gradient-to-b from-black/75 via-black/30 to-transparent" />
        <div className="grain absolute inset-0 opacity-60" />
      </div>

      <div className="container-page relative flex min-h-[46vh] flex-col justify-end pb-8 pt-28 sm:min-h-[56vh] sm:pb-10 sm:pt-32 lg:min-h-[62vh] lg:pb-12">
        <div className="flex items-end gap-4 sm:gap-7">
          {/* Poster */}
          <div className="relative aspect-[2/3] w-24 shrink-0 overflow-hidden rounded-lg shadow-lift ring-1 ring-white/10 sm:w-48 lg:w-56">
            <Artwork
              src={media.poster ?? media.background}
              alt={media.name}
              title={media.name}
              kind="poster"
              eager
              className="h-full w-full"
            />
            {pct !== null ? (
              <div className="absolute inset-x-0 bottom-0 h-1 bg-white/25">
                <div
                  className="h-full bg-brand"
                  style={{ width: `${pct > 0 ? Math.max(3, pct) : 0}%` }}
                />
              </div>
            ) : null}
          </div>

          {/* Title + meta + actions */}
          <div className="min-w-0 flex-1 pb-0.5">
            {showLogo ? (
              <>
                <h1 className="sr-only">{media.name}</h1>
                <img
                  src={media.logo ?? undefined}
                  alt={media.name}
                  onError={() => setLogoFailed(true)}
                  draggable={false}
                  className="max-h-[72px] w-auto max-w-[min(100%,300px)] object-contain object-left drop-shadow-[0_10px_30px_rgba(0,0,0,0.65)] sm:max-h-[118px] sm:max-w-[440px] lg:max-h-[150px] lg:max-w-[560px]"
                />
              </>
            ) : (
              <h1 className="font-display text-[1.9rem] font-extrabold leading-[1.0] tracking-[-0.03em] text-white text-shadow-hero sm:text-5xl lg:text-6xl">
                {media.name}
              </h1>
            )}

            <div className="mt-3.5 flex flex-wrap items-center gap-x-2.5 gap-y-1.5 text-[0.84rem] font-medium text-white/85 sm:text-[0.95rem]">
              {parts.map((part, index) => (
                <span key={part.key} className="inline-flex items-center gap-2.5">
                  {index > 0 ? <Dot /> : null}
                  {part.node}
                </span>
              ))}
            </div>

            {media.genres.length > 0 ? (
              <div className="mt-3 flex flex-wrap gap-1.5">
                {media.genres.slice(0, 6).map((genre) => (
                  <span
                    key={genre}
                    className="rounded-full border border-white/15 bg-white/[0.07] px-2.5 py-1 text-[0.72rem] font-medium text-white/85 backdrop-blur-sm"
                  >
                    {genre}
                  </span>
                ))}
              </div>
            ) : null}

            <div className="mt-5 flex flex-wrap items-center gap-2 sm:mt-6 sm:gap-2.5">
              <Button
                variant="primary"
                size="lg"
                onClick={onPlay}
                icon={<Play className="h-[18px] w-[18px] fill-current" aria-hidden />}
              >
                Play
              </Button>
              <Button
                variant="secondary"
                size="lg"
                onClick={onSelectSource}
                icon={<Layers className="h-[18px] w-[18px]" aria-hidden />}
                className="border border-white/15 bg-white/10 backdrop-blur"
              >
                Select source
              </Button>

              <div className="flex flex-wrap items-center gap-2 sm:ml-1">
                <IconAction
                  label={inWatchlist ? 'Remove from watchlist' : 'Add to watchlist'}
                  pressed={inWatchlist}
                  active={inWatchlist}
                  disabled={watchlistPending}
                  onClick={onToggleWatchlist}
                >
                  <Bookmark className={cn('h-[19px] w-[19px]', inWatchlist && 'fill-current')} aria-hidden />
                </IconAction>
                <IconAction
                  label={isFavorite ? 'Remove from favorites' : 'Add to favorites'}
                  pressed={isFavorite}
                  active={isFavorite}
                  disabled={favoritePending}
                  onClick={onToggleFavorite}
                >
                  <Heart className={cn('h-[19px] w-[19px]', isFavorite && 'fill-current')} aria-hidden />
                </IconAction>
                <IconAction
                  label={watched ? 'Watched' : 'Mark as watched'}
                  pressed={watched}
                  active={watched}
                  disabled={watched || watchedPending}
                  onClick={onMarkWatched}
                >
                  {watched ? (
                    <CheckCircle2 className="h-[19px] w-[19px]" aria-hidden />
                  ) : (
                    <Check className="h-[19px] w-[19px]" aria-hidden />
                  )}
                </IconAction>
                <IconAction label="Share link" onClick={onShare}>
                  <Share2 className="h-[19px] w-[19px]" aria-hidden />
                </IconAction>
                <IconAction label="Add to collection" onClick={onOpenCollection}>
                  <ListPlus className="h-[19px] w-[19px]" aria-hidden />
                </IconAction>
              </div>
            </div>

            {progress && !progress.completed && progress.positionSeconds >= 30 ? (
              <p className="mt-3 text-xs font-medium text-white/65">
                Saved progress{progress.episodeTitle || progress.episodeId ? ' for the last episode' : ''} ·
                resume from {formatSeconds(progress.positionSeconds)}
              </p>
            ) : null}
          </div>
        </div>
      </div>
    </header>
  );
}
