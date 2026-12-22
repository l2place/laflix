import type { ReactNode } from 'react';
import { cn } from '@/lib/utils';

export interface TabItem<T extends string = string> {
  value: T;
  label: string;
  icon?: ReactNode;
  count?: number;
}

export function Tabs<T extends string>({
  items,
  value,
  onChange,
  variant = 'underline',
  className,
}: {
  items: TabItem<T>[];
  value: T;
  onChange: (value: T) => void;
  variant?: 'underline' | 'pill';
  className?: string;
}) {
  if (variant === 'pill') {
    return (
      <div
        role="tablist"
        className={cn(
          'scrollbar-none inline-flex max-w-full items-center gap-1 overflow-x-auto rounded-lg border border-white/[0.07] bg-ink-soft p-1',
          className,
        )}
      >
        {items.map((item) => {
          const active = item.value === value;
          return (
            <button
              key={item.value}
              role="tab"
              type="button"
              aria-selected={active}
              onClick={() => onChange(item.value)}
              className={cn(
                'inline-flex shrink-0 items-center gap-1.5 rounded-md px-3.5 py-1.5 text-sm font-medium transition-colors',
                active ? 'bg-white/[0.12] text-white shadow-sm' : 'text-copy-secondary hover:text-white',
              )}
            >
              {item.icon}
              {item.label}
              {item.count !== undefined ? (
                <span
                  className={cn(
                    'ml-0.5 rounded-full px-1.5 py-0.5 text-[0.68rem] font-semibold leading-none',
                    active ? 'bg-white/15 text-white' : 'bg-white/[0.06] text-copy-muted',
                  )}
                >
                  {item.count}
                </span>
              ) : null}
            </button>
          );
        })}
      </div>
    );
  }

  return (
    <div
      role="tablist"
      className={cn('scrollbar-none flex max-w-full items-center gap-6 overflow-x-auto border-b border-white/[0.07]', className)}
    >
      {items.map((item) => {
        const active = item.value === value;
        return (
          <button
            key={item.value}
            role="tab"
            type="button"
            aria-selected={active}
            onClick={() => onChange(item.value)}
            className={cn(
              'relative inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap pb-3 pt-1 text-sm font-medium transition-colors',
              active ? 'text-white' : 'text-copy-secondary hover:text-white',
            )}
          >
            {item.icon}
            {item.label}
            {item.count !== undefined ? (
              <span className="rounded-full bg-white/[0.08] px-1.5 py-0.5 text-[0.68rem] font-semibold leading-none text-copy-secondary">
                {item.count}
              </span>
            ) : null}
            {active ? (
              <span className="absolute inset-x-0 -bottom-px h-[2px] rounded-full bg-brand" aria-hidden />
            ) : null}
          </button>
        );
      })}
    </div>
  );
}
