import { useEffect, useRef, useState } from 'react';
import { clamp, cn } from '@/lib/utils';

/**
 * Range slider with drag-preview semantics: while dragging (or using the
 * keyboard) the fill and thumb move immediately, but `onCommit` fires once on
 * pointer release (or immediately for keyboard steps). The local draft stays
 * until the parent's value prop catches up, so polling does not yank the thumb
 * back mid-interaction.
 */
export function PlayerSlider({
  value,
  min = 0,
  max,
  step = 1,
  onCommit,
  ariaLabel,
  disabled = false,
  variant = 'seek',
  className,
  formatValue,
  onPreview,
}: {
  value: number;
  min?: number;
  max: number;
  step?: number;
  onCommit: (value: number) => void;
  ariaLabel: string;
  disabled?: boolean;
  variant?: 'seek' | 'volume';
  className?: string;
  formatValue?: (value: number) => string;
  onPreview?: (value: number | null) => void;
}) {
  const [draft, setDraft] = useState<number | null>(null);
  const draftRef = useRef<number | null>(null);
  const draggingRef = useRef(false);
  const commitTimerRef = useRef<number | null>(null);
  const onPreviewRef = useRef(onPreview);
  onPreviewRef.current = onPreview;

  const upper = Math.max(max, min);
  const current = clamp(draft ?? value, min, upper);
  const pct = upper > min ? ((current - min) / (upper - min)) * 100 : 0;

  const applyDraft = (next: number | null) => {
    draftRef.current = next;
    setDraft(next);
    onPreviewRef.current?.(next);
  };

  // Parent value caught up (command response or poll): drop the preview.
  useEffect(() => {
    if (draggingRef.current) return;
    if (commitTimerRef.current !== null) {
      window.clearTimeout(commitTimerRef.current);
      commitTimerRef.current = null;
    }
    if (draftRef.current !== null) {
      draftRef.current = null;
      setDraft(null);
      onPreviewRef.current?.(null);
    }
  }, [value]);

  useEffect(
    () => () => {
      if (commitTimerRef.current !== null) window.clearTimeout(commitTimerRef.current);
    },
    [],
  );

  const releaseDraftLater = () => {
    if (commitTimerRef.current !== null) window.clearTimeout(commitTimerRef.current);
    const snapshot = draftRef.current;
    commitTimerRef.current = window.setTimeout(() => {
      commitTimerRef.current = null;
      if (!draggingRef.current && draftRef.current === snapshot) {
        applyDraft(null);
      }
    }, 1200);
  };

  const handleChange = (raw: string) => {
    if (disabled) return;
    const next = Number(raw);
    if (!Number.isFinite(next)) return;
    const clamped = clamp(next, min, upper);
    applyDraft(clamped);
    if (!draggingRef.current) {
      // Keyboard / assistive tech: commit each step straight away.
      onCommit(clamped);
      releaseDraftLater();
    }
  };

  const handlePointerDown = () => {
    if (disabled) return;
    draggingRef.current = true;
    if (commitTimerRef.current !== null) {
      window.clearTimeout(commitTimerRef.current);
      commitTimerRef.current = null;
    }
  };

  const commitDrag = () => {
    if (!draggingRef.current) return;
    draggingRef.current = false;
    const pending = draftRef.current;
    if (pending !== null) {
      onCommit(pending);
      releaseDraftLater();
    }
  };

  const cancelDrag = () => {
    if (!draggingRef.current) return;
    draggingRef.current = false;
    applyDraft(null);
  };

  const trackHeight = variant === 'seek' ? 'h-1.5' : 'h-1';
  const variantClasses =
    variant === 'seek'
      ? '[&::-webkit-slider-runnable-track]:h-1.5 [&::-moz-range-track]:h-1.5 [&::-webkit-slider-thumb]:-mt-[5px] [&::-webkit-slider-thumb]:h-4 [&::-webkit-slider-thumb]:w-4 [&::-moz-range-thumb]:h-4 [&::-moz-range-thumb]:w-4'
      : '[&::-webkit-slider-runnable-track]:h-1 [&::-moz-range-track]:h-1 [&::-webkit-slider-thumb]:-mt-[5px] [&::-webkit-slider-thumb]:h-3.5 [&::-webkit-slider-thumb]:w-3.5 [&::-moz-range-thumb]:h-3.5 [&::-moz-range-thumb]:w-3.5';

  return (
    <div className={cn('relative flex h-5 min-w-0 items-center', variant === 'seek' ? 'w-full' : 'w-20 sm:w-24', className)}>
      <div
        className={cn(
          'pointer-events-none absolute inset-x-0 top-1/2 -translate-y-1/2 overflow-hidden rounded-full bg-white/20',
          trackHeight,
        )}
        aria-hidden="true"
      >
        <div className="h-full rounded-full bg-brand" style={{ width: `${pct}%` }} />
      </div>
      <input
        type="range"
        min={min}
        max={upper}
        step={step}
        value={current}
        disabled={disabled}
        aria-label={ariaLabel}
        aria-valuetext={formatValue ? formatValue(current) : undefined}
        onChange={(event) => handleChange(event.target.value)}
        onPointerDown={handlePointerDown}
        onPointerUp={commitDrag}
        onPointerCancel={cancelDrag}
        onBlur={() => {
          if (draggingRef.current) commitDrag();
        }}
        className={cn(
          'relative z-10 h-5 w-full cursor-pointer appearance-none bg-transparent disabled:cursor-not-allowed disabled:opacity-40',
          '[&::-webkit-slider-runnable-track]:rounded-full [&::-webkit-slider-runnable-track]:bg-transparent',
          '[&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-white [&::-webkit-slider-thumb]:shadow-[0_2px_10px_rgba(0,0,0,0.65)]',
          '[&::-moz-range-track]:rounded-full [&::-moz-range-track]:bg-transparent',
          '[&::-moz-range-thumb]:rounded-full [&::-moz-range-thumb]:border-0 [&::-moz-range-thumb]:bg-white',
          variantClasses,
        )}
      />
    </div>
  );
}
