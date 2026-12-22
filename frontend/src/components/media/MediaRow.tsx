import { memo, useCallback, useEffect, useRef, useState } from 'react';
import { Link } from 'react-router-dom';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import type { MediaSummary, SectionLayout } from '@/types/api';
import { PosterCard } from './PosterCard';
import { WideCard } from './WideCard';
import { ContinueCard } from './ContinueCard';
import { cn } from '@/lib/utils';

/**
 * Horizontally scrolling content row.
 * - Arrow buttons appear on hover / when the row overflows.
 * - Scroll-snap keeps cards aligned on touch devices.
 * - TV D-pad moves focus between cards and calls scrollIntoView, so the row
 *   works without a pointer.
 * - Items render according to the section layout from the backend.
 */
export const MediaRow = memo(function MediaRow({
  title,
  items,
  layout = 'poster',
  seeAllHref,
  className,
  id,
  priority = false,
}: {
  title: string;
  items: MediaSummary[];
  layout?: SectionLayout;
  seeAllHref?: string | null;
  className?: string;
  id?: string;
  /** Preload the first visible posters eagerly (first row only). */
  priority?: boolean;
}) {
  const scrollerRef = useRef<HTMLDivElement>(null);
  const [edges, setEdges] = useState({ left: false, right: false });

  const updateEdges = useCallback(() => {
    const el = scrollerRef.current;
    if (!el) return;
    const max = el.scrollWidth - el.clientWidth;
    const left = el.scrollLeft > 8;
    const right = max > 8 && el.scrollLeft < max - 8;
    setEdges((prev) => (prev.left === left && prev.right === right ? prev : { left, right }));
  }, []);

  useEffect(() => {
    const el = scrollerRef.current;
    if (!el) return;
    updateEdges();
    const timer = window.setTimeout(updateEdges, 300);
    el.addEventListener('scroll', updateEdges, { passive: true });
    const observer = new ResizeObserver(updateEdges);
    observer.observe(el);
    return () => {
      window.clearTimeout(timer);
      el.removeEventListener('scroll', updateEdges);
      observer.disconnect();
    };
  }, [updateEdges, items.length]);

  const scrollByPage = (dir: -1 | 1) => {
    const el = scrollerRef.current;
    if (!el) return;
    el.scrollBy({ left: dir * Math.round(el.clientWidth * 0.82), behavior: 'smooth' });
  };

  if (items.length === 0) return null;

  const cardWidthClass =
    layout === 'poster'
      ? 'w-[128px] sm:w-[148px] md:w-[var(--poster-row-w)]'
      : 'w-[268px] sm:w-[330px] md:w-[var(--wide-row-w)]';

  return (
    <section className={cn('group/row row-perf relative', className)} id={id} aria-label={title} data-row-id={id}>
      <div className="container-page mb-3 flex items-end justify-between gap-4">
        <h2 className="section-title">{title}</h2>
        {seeAllHref ? (
          <Link
            to={seeAllHref}
            className="group/see inline-flex items-center gap-0.5 rounded text-[0.8rem] font-semibold text-copy-secondary transition-colors hover:text-white"
          >
            See all
            <ChevronRight className="h-4 w-4 transition-transform group-hover/see:translate-x-0.5" aria-hidden />
          </Link>
        ) : null}
      </div>

      <div className="relative">
        <div
          ref={scrollerRef}
          data-row-scroller="true"
          className="scrollbar-none flex snap-x snap-mandatory gap-2.5 overflow-x-auto scroll-smooth px-4 pb-3 pt-1 sm:gap-3 sm:px-6 lg:px-10 xl:px-14"
          style={{ scrollPaddingLeft: '1rem' }}
          role="list"
        >
          {items.map((item, index) => (
            <div
              key={`${item.type}:${item.id}`}
              role="listitem"
              className={cn('shrink-0 snap-start', cardWidthClass)}
            >
              {layout === 'continue' ? (
                <ContinueCard media={item} />
              ) : layout === 'wide' ? (
                <WideCard media={item} />
              ) : (
                <PosterCard media={item} eager={priority && index < 6} />
              )}
            </div>
          ))}
        </div>

        {edges.left ? (
          <button
            type="button"
            aria-label={`Scroll ${title} left`}
            onClick={() => scrollByPage(-1)}
            className="absolute left-2 top-[38%] z-30 hidden h-10 w-10 -translate-y-1/2 items-center justify-center rounded-full border border-white/15 bg-black/70 text-white opacity-0 shadow-lg backdrop-blur transition-all duration-200 hover:bg-white hover:text-ink group-hover/row:opacity-100 focus-visible:opacity-100 md:flex lg:left-3"
          >
            <ChevronLeft className="h-5 w-5" />
          </button>
        ) : null}
        {edges.right ? (
          <button
            type="button"
            aria-label={`Scroll ${title} right`}
            onClick={() => scrollByPage(1)}
            className="absolute right-2 top-[38%] z-30 hidden h-10 w-10 -translate-y-1/2 items-center justify-center rounded-full border border-white/15 bg-black/70 text-white opacity-0 shadow-lg backdrop-blur transition-all duration-200 hover:bg-white hover:text-ink group-hover/row:opacity-100 focus-visible:opacity-100 md:flex lg:right-3"
          >
            <ChevronRight className="h-5 w-5" />
          </button>
        ) : null}
      </div>
    </section>
  );
});
