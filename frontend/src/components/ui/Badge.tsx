import type { ReactNode } from 'react';
import { cn } from '@/lib/utils';

type Tone = 'neutral' | 'brand' | 'success' | 'warning' | 'outline' | 'muted' | 'info';

const TONES: Record<Tone, string> = {
  neutral: 'bg-white/10 text-white',
  brand: 'bg-brand text-white',
  success: 'bg-success/15 text-success',
  warning: 'bg-warning/15 text-warning',
  outline: 'border border-white/15 bg-black/40 text-white/90 backdrop-blur-sm',
  muted: 'bg-white/[0.06] text-copy-secondary',
  info: 'bg-sky-400/15 text-sky-300',
};

export function Badge({
  children,
  tone = 'neutral',
  className,
}: {
  children: ReactNode;
  tone?: Tone;
  className?: string;
}) {
  return (
    <span
      className={cn(
        'inline-flex items-center gap-1 whitespace-nowrap rounded px-1.5 py-0.5 text-[0.68rem] font-semibold uppercase leading-none tracking-[0.06em]',
        TONES[tone],
        className,
      )}
    >
      {children}
    </span>
  );
}
