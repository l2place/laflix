import { useEffect, useState } from 'react';
import { Puzzle } from 'lucide-react';
import { cn } from '@/lib/utils';

/**
 * Add-on icon tile: 48px rounded panel, logo contained on a raised surface.
 * Falls back to a Puzzle glyph when the manifest has no logo or it fails.
 */
export function AddonLogo({
  src,
  name,
  className,
  iconClassName,
}: {
  src: string | null | undefined;
  name: string;
  className?: string;
  iconClassName?: string;
}) {
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    setFailed(false);
  }, [src]);

  const showImage = Boolean(src) && !failed;

  return (
    <div
      className={cn(
        'relative flex h-12 w-12 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-white/[0.06] bg-ink-raised',
        className,
      )}
    >
      {showImage ? (
        <img
          src={src ?? undefined}
          alt=""
          aria-hidden="true"
          loading="lazy"
          decoding="async"
          referrerPolicy="no-referrer"
          onError={() => setFailed(true)}
          className="h-full w-full object-contain p-1.5"
          draggable={false}
        />
      ) : (
        <Puzzle className={cn('h-5 w-5 text-copy-muted', iconClassName)} aria-hidden="true" />
      )}
      <span className="sr-only">{name}</span>
    </div>
  );
}
