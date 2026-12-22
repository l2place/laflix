import type { ReactNode } from 'react';
import { Search, X } from 'lucide-react';
import { SelectInput } from '@/components/ui/Field';

export interface SortOption {
  value: string;
  label: string;
}

/** Search + sort row shared by the grid tabs and the history list. */
export function LibraryToolbar({
  query,
  onQueryChange,
  placeholder,
  sort,
  onSortChange,
  sortOptions,
  countLabel,
  children,
}: {
  query: string;
  onQueryChange: (value: string) => void;
  placeholder: string;
  sort: string;
  onSortChange: (value: string) => void;
  sortOptions: SortOption[];
  countLabel: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div className="flex flex-col gap-3 sm:flex-row sm:flex-wrap sm:items-center">
      <div className="relative min-w-0 flex-1 sm:min-w-[220px] sm:max-w-sm">
        <Search
          className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-copy-muted"
          aria-hidden
        />
        <input
          type="search"
          value={query}
          onChange={(event) => onQueryChange(event.target.value)}
          placeholder={placeholder}
          aria-label={placeholder}
          className="input-base h-10 pl-9 pr-9 [&::-webkit-search-cancel-button]:appearance-none"
        />
        {query ? (
          <button
            type="button"
            onClick={() => onQueryChange('')}
            aria-label="Clear search"
            className="absolute right-2 top-1/2 inline-flex h-6 w-6 -translate-y-1/2 items-center justify-center rounded-full text-copy-muted transition-colors hover:bg-white/10 hover:text-white"
          >
            <X className="h-3.5 w-3.5" aria-hidden />
          </button>
        ) : null}
      </div>
      <div className="flex flex-wrap items-center gap-2.5 sm:ml-auto">
        <span className="whitespace-nowrap text-xs font-medium tabular-nums text-copy-muted">{countLabel}</span>
        <SelectInput
          value={sort}
          onChange={(event) => onSortChange(event.target.value)}
          options={sortOptions}
          aria-label="Sort"
          className="h-10 w-[172px]"
        />
        {children}
      </div>
    </div>
  );
}
