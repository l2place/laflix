import type { MediaSummary } from '@/types/api';
import { PosterCard } from './PosterCard';
import { cn } from '@/lib/utils';

/**
 * Responsive poster grid. Column density follows the user's Poster Size
 * setting (`--poster-min`, set on <body> by applyAppearance).
 */
export function MediaGrid({
  items,
  className,
  eagerCount = 10,
}: {
  items: MediaSummary[];
  className?: string;
  eagerCount?: number;
}) {
  return (
    <div
      className={cn('grid gap-x-3 gap-y-6 sm:gap-x-4 sm:gap-y-7', className)}
      style={{ gridTemplateColumns: 'repeat(auto-fill, minmax(min(100%, var(--poster-min)), 1fr))' }}
    >
      {items.map((item, index) => (
        <PosterCard key={`${item.type}:${item.id}`} media={item} eager={index < eagerCount} />
      ))}
    </div>
  );
}
