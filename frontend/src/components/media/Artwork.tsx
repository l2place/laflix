import { useEffect, useState } from 'react';
import { Film, Tv } from 'lucide-react';
import { cn, hueFromString } from '@/lib/utils';

type ArtKind = 'poster' | 'backdrop' | 'thumb';

/**
 * Image with graceful failure handling: while loading (or when the remote
 * artwork is missing) it renders a cinematic gradient tile derived from the
 * title, so layouts never collapse into broken-image icons.
 */
export function Artwork({
  src,
  alt,
  title,
  kind = 'poster',
  className,
  imgClassName,
  eager = false,
  sizes,
}: {
  src: string | null | undefined;
  alt: string;
  title: string;
  kind?: ArtKind;
  className?: string;
  imgClassName?: string;
  eager?: boolean;
  sizes?: string;
}) {
  const [status, setStatus] = useState<'loading' | 'loaded' | 'error'>(src ? 'loading' : 'error');

  useEffect(() => {
    setStatus(src ? 'loading' : 'error');
  }, [src]);

  const hue = hueFromString(title || 'laflix');
  const Icon = kind === 'poster' ? Film : Tv;

  return (
    <div className={cn('relative overflow-hidden bg-ink-card', className)}>
      <div
        className="absolute inset-0 transition-opacity duration-500"
        style={{
          background: `radial-gradient(120% 90% at 20% 0%, hsl(${hue} 38% 26%) 0%, hsl(${(hue + 40) % 360} 32% 14%) 45%, #101012 100%)`,
        }}
        aria-hidden="true"
      />
      <div className="absolute inset-0 flex flex-col items-center justify-center gap-2 px-3 text-center" aria-hidden="true">
        <Icon className={cn('text-white/20', kind === 'poster' ? 'h-9 w-9' : 'h-8 w-8')} />
        {kind === 'poster' ? (
          <span className="line-clamp-2 max-w-full font-display text-[0.78rem] font-bold uppercase tracking-[0.12em] text-white/45">
            {title}
          </span>
        ) : null}
      </div>
      {src ? (
        <img
          src={src}
          alt={alt}
          loading={eager ? 'eager' : 'lazy'}
          decoding="async"
          referrerPolicy="no-referrer"
          sizes={sizes}
          onLoad={() => setStatus('loaded')}
          onError={() => setStatus('error')}
          className={cn(
            'relative h-full w-full object-cover transition-[opacity,transform] duration-700',
            status === 'loaded' ? 'opacity-100' : 'opacity-0',
            imgClassName,
          )}
          draggable={false}
        />
      ) : null}
    </div>
  );
}
