import type { ReactNode } from 'react';
import type { LucideIcon } from 'lucide-react';
import { AlertTriangle, Loader2, RefreshCw } from 'lucide-react';
import { cn } from '@/lib/utils';
import { Button } from './Button';

export function Spinner({ className, label }: { className?: string; label?: string }) {
  return (
    <span className={cn('inline-flex items-center gap-2 text-sm text-copy-secondary', className)} role="status">
      <Loader2 className="h-4 w-4 animate-spin" aria-hidden />
      {label ? <span>{label}</span> : null}
    </span>
  );
}

export function PageSpinner({ label = 'Loading' }: { label?: string }) {
  return (
    <div className="flex min-h-[55vh] flex-col items-center justify-center gap-4" role="status">
      <div className="relative flex h-14 w-14 items-center justify-center">
        <span className="absolute inset-0 rounded-full border-2 border-white/10" />
        <Loader2 className="h-6 w-6 animate-spin text-brand" aria-hidden />
      </div>
      <p className="text-sm text-copy-secondary">{label}</p>
    </div>
  );
}

export function Skeleton({ className }: { className?: string }) {
  return <div className={cn('shimmer rounded-md', className)} aria-hidden />;
}

export function PosterSkeleton() {
  return (
    <div className="space-y-2.5">
      <Skeleton className="aspect-[2/3] w-full rounded-lg" />
      <Skeleton className="h-3.5 w-4/5" />
      <Skeleton className="h-3 w-1/3" />
    </div>
  );
}

export function PosterGridSkeleton({ count = 12 }: { count?: number }) {
  return (
    <div className="grid grid-cols-2 gap-x-3 gap-y-6 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6">
      {Array.from({ length: count }).map((_, i) => (
        <PosterSkeleton key={i} />
      ))}
    </div>
  );
}

export function RowSkeleton({ layout = 'poster' }: { layout?: 'poster' | 'wide' }) {
  const width = layout === 'wide' ? 'w-[300px] sm:w-[360px]' : 'w-[140px] sm:w-[160px]';
  const aspect = layout === 'wide' ? 'aspect-video' : 'aspect-[2/3]';
  return (
    <div className="flex gap-3 overflow-hidden px-4 sm:px-6 lg:px-14">
      {Array.from({ length: 7 }).map((_, i) => (
        <div key={i} className={cn('shrink-0 space-y-2', width)}>
          <Skeleton className={cn('w-full rounded-lg', aspect)} />
          <Skeleton className="h-3 w-3/4" />
        </div>
      ))}
    </div>
  );
}

export function EmptyState({
  icon: Icon,
  title,
  description,
  action,
  className,
}: {
  icon?: LucideIcon;
  title: string;
  description?: string;
  action?: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        'flex flex-col items-center justify-center rounded-xl border border-dashed border-white/10 bg-white/[0.02] px-6 py-14 text-center',
        className,
      )}
    >
      {Icon ? (
        <div className="mb-4 flex h-12 w-12 items-center justify-center rounded-full bg-white/[0.06] text-copy-secondary">
          <Icon className="h-5 w-5" aria-hidden />
        </div>
      ) : null}
      <h3 className="font-display text-lg font-bold text-white">{title}</h3>
      {description ? <p className="mt-2 max-w-md text-sm leading-relaxed text-copy-secondary">{description}</p> : null}
      {action ? <div className="mt-6">{action}</div> : null}
    </div>
  );
}

export function ErrorState({
  title = 'Something went wrong',
  message,
  onRetry,
  className,
}: {
  title?: string;
  message: string;
  onRetry?: () => void;
  className?: string;
}) {
  return (
    <div
      className={cn(
        'flex flex-col items-center justify-center rounded-xl border border-brand/20 bg-brand/[0.05] px-6 py-12 text-center',
        className,
      )}
      role="alert"
    >
      <div className="mb-4 flex h-12 w-12 items-center justify-center rounded-full bg-brand/15 text-[#ff6b72]">
        <AlertTriangle className="h-5 w-5" aria-hidden />
      </div>
      <h3 className="font-display text-lg font-bold text-white">{title}</h3>
      <p className="mt-2 max-w-lg text-sm leading-relaxed text-copy-secondary">{message}</p>
      {onRetry ? (
        <Button className="mt-5" variant="secondary" size="sm" icon={<RefreshCw className="h-3.5 w-3.5" />} onClick={onRetry}>
          Try again
        </Button>
      ) : null}
    </div>
  );
}

export function InlineNotice({
  children,
  tone = 'info',
  className,
}: {
  children: ReactNode;
  tone?: 'info' | 'warning' | 'error';
  className?: string;
}) {
  const tones = {
    info: 'border-white/10 bg-white/[0.04] text-copy-secondary',
    warning: 'border-warning/25 bg-warning/[0.07] text-warning',
    error: 'border-brand/25 bg-brand/[0.07] text-[#ff8b90]',
  } as const;
  return (
    <div className={cn('flex items-start gap-2.5 rounded-lg border px-3.5 py-2.5 text-sm', tones[tone], className)}>
      {children}
    </div>
  );
}
