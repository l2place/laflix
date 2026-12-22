import { useCallback, useEffect, useMemo, useState } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { AnimatePresence, motion } from 'framer-motion';
import { Check, Info, Play, Plus, Star } from 'lucide-react';
import type { MediaSummary } from '@/types/api';
import { Artwork } from './Artwork';
import { cn, formatRating, formatRuntime, mediaYear } from '@/lib/utils';
import { useToggleWatchlist } from '@/hooks/useMediaActions';
import { useUiStore } from '@/stores/uiStore';

const ROTATE_MS = 14_000;

function HeroTitleLogo({ media, eager }: { media: MediaSummary; eager: boolean }) {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [media.id, media.logo]);
  if (media.logo && !failed) {
    return (
      <img
        src={media.logo}
        alt={media.name}
        loading={eager ? 'eager' : 'lazy'}
        onError={() => setFailed(true)}
        draggable={false}
        className="max-h-[110px] w-auto max-w-[min(100%,460px)] object-contain object-left drop-shadow-[0_10px_30px_rgba(0,0,0,0.65)] sm:max-h-[140px] lg:max-h-[170px] lg:max-w-[540px]"
      />
    );
  }
  return (
    <h1 className="max-w-4xl font-display text-[2.25rem] font-extrabold leading-[0.98] tracking-[-0.03em] text-white text-shadow-hero sm:text-[3.4rem] lg:text-[4.6rem]">
      {media.name}
    </h1>
  );
}

/**
 * Cinematic homepage hero. Featured titles come from the backend (the first
 * items of configured hero catalogs). Backdrops crossfade on a timer that
 * pauses while the user hovers or focuses the hero.
 */
export function Hero({ items }: { items: MediaSummary[] }) {
  const navigate = useNavigate();
  const toggleWatchlist = useToggleWatchlist();
  const reduceMotion = useUiStore((s) => s.reduceMotion);
  const [index, setIndex] = useState(0);
  const [paused, setPaused] = useState(false);
  const safeIndex = Math.min(index, Math.max(0, items.length - 1));
  const media = items[safeIndex];
  const [bgFailed, setBgFailed] = useState(false);

  useEffect(() => {
    setIndex(0);
  }, [items]);

  useEffect(() => {
    setBgFailed(false);
  }, [media?.id, media?.background]);

  const go = useCallback(
    (dir: 1 | -1) => {
      if (items.length <= 1) return;
      setIndex((current) => (current + dir + items.length) % items.length);
    },
    [items.length],
  );

  useEffect(() => {
    if (paused || items.length <= 1) return;
    const id = window.setInterval(() => go(1), ROTATE_MS);
    return () => window.clearInterval(id);
  }, [paused, go, items.length]);

  const metaLine = useMemo(() => {
    if (!media) return [];
    return [
      mediaYear(media),
      formatRating(media.imdbRating) ? `★ ${formatRating(media.imdbRating)}` : null,
      formatRuntime(media.runtime),
      media.type === 'series' ? 'Series' : media.type === 'movie' ? 'Film' : null,
    ].filter((v): v is string => Boolean(v));
  }, [media]);

  if (!media) return null;

  const detailHref = `/details/${media.type}/${encodeURIComponent(media.id)}`;
  const backdrop = media.background ?? media.poster;

  return (
    <section
      className="group/hero relative isolate min-h-[78vh] w-full overflow-hidden sm:min-h-[84vh] lg:min-h-[88vh]"
      onMouseEnter={() => setPaused(true)}
      onMouseLeave={() => setPaused(false)}
      onFocusCapture={() => setPaused(true)}
      onBlurCapture={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setPaused(false);
      }}
      aria-roledescription="carousel"
      aria-label="Featured titles"
    >
      {/* Backdrop layer */}
      <AnimatePresence mode="sync" initial={false}>
        <motion.div
          key={`${media.id}-bg`}
          className="absolute inset-0 -z-10"
          initial={{ opacity: 0, scale: reduceMotion ? 1 : 1.035 }}
          animate={{ opacity: 1, scale: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: reduceMotion ? 0.15 : 1.1, ease: [0.22, 1, 0.36, 1] }}
        >
          {backdrop && !bgFailed ? (
            <img
              src={backdrop}
              alt=""
              aria-hidden="true"
              className="h-full w-full object-cover object-[center_22%]"
              onError={() => setBgFailed(true)}
              draggable={false}
            />
          ) : (
            <Artwork
              src={media.poster}
              alt=""
              title={media.name}
              kind="backdrop"
              eager
              className="h-full w-full"
            />
          )}
        </motion.div>
      </AnimatePresence>

      {/* Cinematic overlays */}
      <div className="absolute inset-0 -z-10 bg-gradient-to-r from-ink via-ink/70 to-transparent" aria-hidden="true" />
      <div className="absolute inset-0 -z-10 bg-gradient-to-t from-ink via-ink/20 to-transparent" aria-hidden="true" />
      <div className="cinema-fade-top absolute inset-x-0 top-0 -z-10 h-40" aria-hidden="true" />
      <div className="cinema-fade-bottom absolute inset-x-0 bottom-0 -z-10 h-40" aria-hidden="true" />
      <div className="grain pointer-events-none absolute inset-0 -z-10 opacity-70" aria-hidden="true" />

      {/* Content */}
      <div className="container-page relative flex min-h-[78vh] flex-col justify-end pb-14 pt-36 sm:min-h-[84vh] sm:pb-16 lg:min-h-[88vh] lg:pb-20 lg:pt-44">
        <div className="max-w-[760px]">
          <AnimatePresence mode="wait" initial={false}>
            <motion.div
              key={media.id}
              initial={{ opacity: 0, y: reduceMotion ? 0 : 16 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: reduceMotion ? 0 : -10 }}
              transition={{ duration: reduceMotion ? 0.12 : 0.45, ease: [0.22, 1, 0.36, 1] }}
            >
              <div className="mb-4 flex items-center gap-2.5">
                <span className="h-[3px] w-6 rounded-full bg-brand" aria-hidden="true" />
                <span className="text-[0.7rem] font-bold uppercase tracking-[0.26em] text-white/85">
                  Featured on LAFLIX
                </span>
              </div>

              <HeroTitleLogo media={media} eager />

              <div className="mt-4 flex flex-wrap items-center gap-x-3 gap-y-1.5 text-sm font-medium text-white/85 sm:mt-5 sm:text-[0.95rem]">
                {metaLine.map((part, i) => (
                  <span key={part} className="inline-flex items-center gap-3">
                    {i > 0 ? <span className="h-1 w-1 rounded-full bg-white/35" aria-hidden="true" /> : null}
                    <span className={part.startsWith('★') ? 'inline-flex items-center gap-1 font-semibold text-white' : undefined}>
                      {part.startsWith('★') ? <Star className="h-3.5 w-3.5 fill-warning text-warning" aria-hidden /> : null}
                      {part.replace('★ ', '')}
                    </span>
                  </span>
                ))}
              </div>

              {media.genres.length > 0 ? (
                <div className="mt-2.5 flex flex-wrap gap-1.5">
                  {media.genres.slice(0, 4).map((genre) => (
                    <span
                      key={genre}
                      className="rounded-full border border-white/15 bg-white/[0.06] px-2.5 py-[3px] text-[0.7rem] font-medium text-white/80 backdrop-blur-sm"
                    >
                      {genre}
                    </span>
                  ))}
                </div>
              ) : null}

              {media.description ? (
                <p className="mt-4 line-clamp-3 max-w-[600px] text-[0.92rem] leading-relaxed text-white/78 sm:text-[0.98rem]">
                  {media.description}
                </p>
              ) : null}

              <div className="mt-7 flex flex-wrap items-center gap-2.5 sm:gap-3">
                <Link
                  to={`${detailHref}?play=1`}
                  data-focusable="true"
                  className="inline-flex h-11 items-center gap-2 rounded-md bg-white px-6 text-[0.95rem] font-semibold text-ink shadow-[0_14px_34px_-12px_rgba(255,255,255,0.45)] transition-all duration-200 hover:bg-white/85 active:scale-[0.98] sm:h-12 sm:px-7"
                >
                  <Play className="h-4.5 w-4.5 h-[18px] w-[18px] fill-current" aria-hidden />
                  Play
                </Link>
                <button
                  type="button"
                  onClick={() => navigate(detailHref)}
                  className="inline-flex h-11 items-center gap-2 rounded-md border border-white/15 bg-white/[0.12] px-5 text-[0.95rem] font-semibold text-white backdrop-blur-md transition-all duration-200 hover:bg-white/[0.2] active:scale-[0.98] sm:h-12 sm:px-6"
                >
                  <Info className="h-[18px] w-[18px]" aria-hidden />
                  More Info
                </button>
                <button
                  type="button"
                  aria-label={media.inWatchlist ? 'Remove from watchlist' : 'Add to watchlist'}
                  aria-pressed={media.inWatchlist}
                  disabled={toggleWatchlist.isPending}
                  onClick={() => toggleWatchlist.mutate({ media, next: !media.inWatchlist })}
                  className={cn(
                    'inline-flex h-11 w-11 items-center justify-center rounded-full border backdrop-blur-md transition-all duration-200 active:scale-95 sm:h-12 sm:w-12',
                    media.inWatchlist
                      ? 'border-white/30 bg-white text-ink'
                      : 'border-white/20 bg-black/30 text-white hover:bg-white/15',
                  )}
                  title={media.inWatchlist ? 'In your watchlist' : 'Add to watchlist'}
                >
                  {media.inWatchlist ? <Check className="h-5 w-5" /> : <Plus className="h-5 w-5" />}
                </button>
              </div>
            </motion.div>
          </AnimatePresence>
        </div>

        {/* Rotation controls */}
        {items.length > 1 ? (
          <div className="mt-9 flex items-center gap-3">
            <div className="flex items-center gap-1.5" role="tablist" aria-label="Choose featured title">
              {items.map((item, i) => {
                const active = i === safeIndex;
                return (
                  <button
                    key={item.id}
                    type="button"
                    role="tab"
                    aria-selected={active}
                    aria-label={`Show ${item.name}`}
                    onClick={() => setIndex(i)}
                    className={cn(
                      'h-1.5 rounded-full transition-all duration-300',
                      active ? 'w-8 bg-brand' : 'w-4 bg-white/25 hover:bg-white/50',
                    )}
                  />
                );
              })}
            </div>
            <span className="ml-1 text-xs tabular-nums text-white/45">
              {String(safeIndex + 1).padStart(2, '0')} / {String(items.length).padStart(2, '0')}
            </span>
          </div>
        ) : null}
      </div>
    </section>
  );
}
