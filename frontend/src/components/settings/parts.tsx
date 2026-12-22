import { useId, type ReactNode } from 'react';
import { cn } from '@/lib/utils';

/** Section title + one-line description shown at the top of each settings section. */
export function SectionHeading({ title, description }: { title: string; description: string }) {
  return (
    <header>
      <h2 className="font-display text-2xl font-extrabold tracking-[-0.02em] text-white sm:text-[1.75rem]">
        {title}
      </h2>
      <p className="mt-1.5 max-w-2xl text-sm leading-relaxed text-copy-secondary">{description}</p>
    </header>
  );
}

/** Rounded panel grouping related settings under one heading + divider. */
export function SettingsGroup({
  title,
  description,
  children,
  className,
  contentClassName,
}: {
  title: ReactNode;
  description?: ReactNode;
  children: ReactNode;
  className?: string;
  contentClassName?: string;
}) {
  return (
    <section className={cn('rounded-xl border border-white/[0.06] bg-ink-card/70 p-5 sm:p-6', className)}>
      <div>
        <h3 className="font-display text-base font-bold text-white sm:text-[1.05rem]">{title}</h3>
        {description ? (
          <p className="mt-1 text-xs leading-relaxed text-copy-secondary sm:text-[0.8rem]">{description}</p>
        ) : null}
      </div>
      <div className={cn('mt-4 border-t border-white/[0.06]', contentClassName)}>{children}</div>
    </section>
  );
}

/** Labelled range input with a live value pill and optional hint. */
export function SliderControl({
  label,
  hint,
  value,
  min,
  max,
  step,
  format,
  onChange,
}: {
  label: string;
  hint?: string;
  value: number;
  min: number;
  max: number;
  step: number;
  format: (value: number) => string;
  onChange: (value: number) => void;
}) {
  const id = useId();
  return (
    <div>
      <div className="flex items-baseline justify-between gap-4">
        <label htmlFor={id} className="text-sm font-medium text-white">
          {label}
        </label>
        <span className="rounded-md border border-white/10 bg-white/[0.04] px-2 py-0.5 font-mono text-xs font-semibold tabular-nums text-white">
          {format(value)}
        </span>
      </div>
      <input
        id={id}
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
        className="mt-2.5 w-full cursor-pointer accent-brand"
      />
      {hint ? <p className="mt-2 text-xs leading-relaxed text-copy-muted">{hint}</p> : null}
    </div>
  );
}
