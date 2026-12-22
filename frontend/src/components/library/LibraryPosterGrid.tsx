import type { MediaSummary } from '@/types/api';
import { PosterCard } from '@/components/media/PosterCard';
import { cn } from '@/lib/utils';

/**
 * Poster grid for library tabs and collections. Mirrors MediaGrid's responsive
 * column sizing (`--poster-min`, set by the Poster Size settings) and adds the
 * optional remove action exposed by PosterCard.
 */
export function LibraryPosterGrid({
  items,
  onRemove,
  removeLabel,
  className,
}: {
  items: MediaSummary[];
  onRemove?: (media: MediaSummary) => void;
  removeLabel?: (media: MediaSummary) => string;
  className?: string;
}) {
  return (
    <div
      className={cn('grid gap-x-3 gap-y-6 sm:gap-x-4 sm:gap-y-7', className)}
      style={{ gridTemplateColumns: 'repeat(auto-fill, minmax(min(100%, var(--poster-min)), 1fr))' }}
    >
      {items.map((item, index) => (
        <PosterCard
          key={`${item.type}:${item.id}`}
          media={item}
          eager={index < 10}
          onRemove={onRemove ? () => onRemove(item) : undefined}
          removeLabel={removeLabel ? removeLabel(item) : undefined}
        />
      ))}
    </div>
  );
}
