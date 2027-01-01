import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Link } from 'react-router-dom';
import { Loader2, Play, Plus, Star, Check, X } from 'lucide-react';
import clsx from 'clsx';
import type { MetaItem } from '@/lib/types';
import { metaKeyOf } from '@/lib/store';

export function LogoMark({ size = 34 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 250 250" aria-hidden="true" className="shrink-0">
      <rect width="250" height="250" rx="55" fill="#E50914" />
      <path d="M177.5 0 250 72.5H177.5Z" fill="#9E0810" />
      <path d="M177.5 0 250 72.5" fill="none" stroke="#7D060C" strokeWidth="2.2" />
      <path d="M52.5 57.5H132.5V137.5H195V195H52.5Z" fill="#FFFFFF" />
    </svg>
  );
}

export function Logo({ onClick }: { onClick?: () => void }) {
  return (
    <Link to="/" onClick={onClick} className="flex shrink-0 items-center gap-2.5" aria-label="LAFLIX home">
      <LogoMark size={31} />
      <span className="font-display text-[1.42rem] leading-none tracking-[0.01em] text-white">LAFLIX</span>
    </Link>
  );
}

export function Spinner({ size = 22, className }: { size?: number; className?: string }) {
  return <Loader2 size={size} className={clsx('animate-spin text-muted', className)} />;
}

export function Toggle({ checked, onChange, label }: { checked: boolean; onChange: (v: boolean) => void; label?: string }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className={clsx(
        'relative inline-flex h-[28px] w-[48px] shrink-0 cursor-pointer items-center rounded-full border transition-colors duration-200 focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent',
        checked ? 'border-accent bg-accent hover:bg-accent-hover' : 'border-white/15 bg-white/15 hover:bg-white/25',
      )}
    >
      <span
        className={clsx(
          'pointer-events-none absolute left-[3px] top-1/2 h-[20px] w-[20px] -translate-y-1/2 rounded-full bg-white shadow-[0_1px_4px_rgba(0,0,0,0.45)] transition-transform duration-200 ease-out',
          checked ? 'translate-x-[22px]' : 'translate-x-0',
        )}
      />
    </button>
  );
}

export function EmptyState({ title, body, action }: { title: string; body?: string; action?: ReactNode }) {
  return (
    <div className="flex flex-col items-center justify-center px-6 py-20 text-center">
      <h3 className="text-[1.35rem] font-semibold text-white">{title}</h3>
      {body && <p className="mt-2 max-w-md text-[0.92rem] text-muted">{body}</p>}
      {action && <div className="mt-5">{action}</div>}
    </div>
  );
}

/** Poster tile with native-style initial fallback and hover actions. */
export function PosterCard({
  meta,
  onOpen,
  progress,
  onPlay,
  onToggleList,
  inList,
  className,
  size = 'md',
}: {
  meta: MetaItem;
  onOpen: (meta: MetaItem) => void;
  progress?: number;
  onPlay?: (meta: MetaItem) => void;
  onToggleList?: (meta: MetaItem) => void;
  inList?: boolean;
  className?: string;
  size?: 'sm' | 'md' | 'lg';
}) {
  const [broken, setBroken] = useState(false);
  const img = meta.poster || meta.background;
  const ratio = size === 'lg' ? 'w-[196px] sm:w-[214px]' : size === 'sm' ? 'w-[124px] sm:w-[140px]' : 'w-[150px] sm:w-[178px]';
  return (
    <div className={clsx('group/poster relative shrink-0', ratio, className)}>
      <button
        type="button"
        onClick={() => onOpen(meta)}
        className="relative block aspect-[2/3] w-full overflow-hidden rounded-[8px] border border-white/[0.08] bg-[#1c1c1c] text-left shadow-[0_8px_24px_rgba(0,0,0,0.35)] transition duration-200 hover:z-10 hover:-translate-y-0.5 hover:border-white/25 hover:shadow-card focus-visible:z-10"
        aria-label={`Open ${meta.name}`}
      >
        {img && !broken ? (
          <img
            src={img}
            alt=""
            loading="lazy"
            referrerPolicy="no-referrer"
            onError={() => setBroken(true)}
            className="h-full w-full object-cover transition duration-300 group-hover/poster:scale-[1.03]"
          />
        ) : (
          <span className="flex h-full w-full items-center justify-center bg-gradient-to-br from-[#262626] to-[#151515] font-display text-5xl text-white/20">
            {(meta.name || '?').slice(0, 1).toUpperCase()}
          </span>
        )}
        <span className="pointer-events-none absolute inset-x-0 bottom-0 h-1/2 bg-gradient-to-t from-black/80 to-transparent opacity-0 transition-opacity duration-200 group-hover/poster:opacity-100" />
        <span className="pointer-events-none absolute inset-x-0 bottom-0 translate-y-2 p-2.5 opacity-0 transition duration-200 group-hover/poster:translate-y-0 group-hover/poster:opacity-100">
          <span className="block truncate text-[0.82rem] font-semibold text-white">{meta.name}</span>
          <span className="mt-0.5 block text-[0.7rem] text-muted">
            {[meta.releaseInfo, meta.imdbRating ? `IMDb ${meta.imdbRating}` : ''].filter(Boolean).join(' · ')}
          </span>
        </span>
        {typeof progress === 'number' && progress > 0 && (
          <span className="absolute inset-x-0 bottom-0 h-[3px] bg-white/20">
            <span className="block h-full bg-accent" style={{ width: `${Math.min(100, Math.max(2, progress * 100))}%` }} />
          </span>
        )}
      </button>
      <div className="pointer-events-none absolute left-1.5 top-1.5 flex gap-1 opacity-0 transition-opacity duration-150 group-hover/poster:pointer-events-auto group-hover/poster:opacity-100">
        {onPlay && (
          <button
            type="button"
            onClick={(e) => { e.stopPropagation(); onPlay(meta); }}
            className="flex h-7 w-7 items-center justify-center rounded-full bg-white text-black shadow hover:bg-white/85"
            aria-label={`Play ${meta.name}`}
          >
            <Play size={13} fill="currentColor" />
          </button>
        )}
        {onToggleList && (
          <button
            type="button"
            onClick={(e) => { e.stopPropagation(); onToggleList(meta); }}
            className={clsx(
              'flex h-7 w-7 items-center justify-center rounded-full shadow',
              inList ? 'bg-accent text-white' : 'bg-black/75 text-white hover:bg-black',
            )}
            aria-label={inList ? 'Remove from My List' : 'Add to My List'}
          >
            {inList ? <Check size={14} /> : <Plus size={14} />}
          </button>
        )}
      </div>
    </div>
  );
}

export function SkeletonGrid({ count = 12 }: { count?: number }) {
  return (
    <div className="grid grid-cols-3 gap-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-8">
      {Array.from({ length: count }).map((_, i) => (
        <div key={i} className="skeleton aspect-[2/3] w-full rounded-[8px]" />
      ))}
    </div>
  );
}

export function SkeletonRow({ size = 'md' }: { size?: 'sm' | 'md' | 'lg' }) {
  const w = size === 'lg' ? 'w-[196px] sm:w-[214px]' : size === 'sm' ? 'w-[124px] sm:w-[140px]' : 'w-[150px] sm:w-[178px]';
  return (
    <div className="flex gap-3 overflow-hidden">
      {Array.from({ length: 8 }).map((_, i) => (
        <div key={i} className={clsx('skeleton aspect-[2/3] shrink-0 rounded-[8px]', w)} />
      ))}
    </div>
  );
}

/** Hook: close on Escape and lock background scroll while a modal is open. */
export function useModalLock(open: boolean, onClose: () => void) {
  useEffect(() => {
    if (!open) return;
    const prev = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose(); };
    window.addEventListener('keydown', onKey);
    return () => {
      document.body.style.overflow = prev;
      window.removeEventListener('keydown', onKey);
    };
  }, [open, onClose]);
}

export function Toaster() {
  // Rendered from App with store data; this tiny component is kept here for layout parity.
  return null;
}

export function IconClose({ onClick }: { onClick: () => void }) {
  return (
    <button type="button" onClick={onClick} aria-label="Close" className="flex h-9 w-9 items-center justify-center rounded-full bg-black/60 text-white transition hover:bg-black/85">
      <X size={18} />
    </button>
  );
}

export function Stars({ rating }: { rating?: string }) {
  if (!rating) return null;
  const n = Number(rating);
  if (!isFinite(n)) return null;
  return (
    <span className="inline-flex items-center gap-1 text-[0.8rem] text-muted">
      <Star size={13} className="fill-yellow-400 text-yellow-400" />
      {rating}
    </span>
  );
}

/** Small helper used by library rows to read a stable key. */
export function useKeyedMeta(meta: MetaItem) {
  const ref = useRef(metaKeyOf(meta));
  ref.current = metaKeyOf(meta);
  return ref;
}
