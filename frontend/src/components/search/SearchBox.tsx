import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent,
} from 'react';
import { useQuery } from '@tanstack/react-query';
import { Clock, Loader2, Search, X } from 'lucide-react';
import { api } from '@/lib/api';
import { cn } from '@/lib/utils';
import { useDebounce } from '@/hooks/useDebounce';
import { Spinner } from '@/components/ui/States';

interface SuggestionItem {
  text: string;
  recent: boolean;
}

export interface SearchBoxProps {
  value: string;
  onChange: (value: string) => void;
  onSubmit: () => void;
  /** True while a search request is in flight or the debounce is settling. */
  fetching: boolean;
  /** Recent search history, newest first. */
  recent: string[];
}

/**
 * Search input with debounced suggestion history merge, keyboard navigation
 * and a "/" focus shortcut. The form never reloads the page.
 */
export function SearchBox({ value, onChange, onSubmit, fetching, recent }: SearchBoxProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const [focused, setFocused] = useState(false);
  const [dismissed, setDismissed] = useState(false);
  const [highlight, setHighlight] = useState(-1);

  const trimmed = value.trim();
  const suggestionTerm = useDebounce(trimmed, 200);

  const suggestionsQuery = useQuery({
    queryKey: ['search-suggestions', suggestionTerm],
    queryFn: () => api.search.suggestions(suggestionTerm),
    enabled: suggestionTerm.length >= 2,
    staleTime: 5 * 60_000,
  });

  const items = useMemo<SuggestionItem[]>(() => {
    if (trimmed.length < 2) return [];
    const out: SuggestionItem[] = [];
    const seen = new Set<string>();
    const lower = trimmed.toLowerCase();
    const add = (text: string, isRecent: boolean) => {
      const clean = text.trim();
      if (!clean) return;
      const key = clean.toLowerCase();
      if (key === lower || seen.has(key)) return;
      seen.add(key);
      out.push({ text: clean, recent: isRecent });
    };

    // Recent searches that match what is being typed come first.
    for (const entry of recent) {
      if (entry.toLowerCase().includes(lower)) add(entry, true);
    }
    for (const suggestion of suggestionsQuery.data?.suggestions ?? []) {
      add(suggestion, false);
    }
    return out.slice(0, 6);
  }, [trimmed, recent, suggestionsQuery.data]);

  const showDropdown =
    focused &&
    !dismissed &&
    trimmed.length >= 2 &&
    (items.length > 0 || suggestionsQuery.isFetching);

  // Clamp the highlighted row whenever the visible list changes.
  useEffect(() => {
    setHighlight((current) => (current >= items.length ? -1 : current));
  }, [items.length]);

  // Desktop auto-focus on mount.
  useEffect(() => {
    if (typeof window === 'undefined') return;
    if (window.matchMedia('(min-width: 768px)').matches) {
      inputRef.current?.focus();
    }
  }, []);

  // "/" anywhere on the page focuses the search box.
  useEffect(() => {
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key !== '/' || event.metaKey || event.ctrlKey || event.altKey) return;
      const target = event.target as HTMLElement | null;
      const tag = target?.tagName?.toLowerCase() ?? '';
      if (tag === 'input' || tag === 'textarea' || tag === 'select' || target?.isContentEditable) {
        return;
      }
      if (document.querySelector('[data-modal-open="true"]')) return;
      event.preventDefault();
      inputRef.current?.focus();
      inputRef.current?.select();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  // Close the suggestions when clicking outside the search box.
  useEffect(() => {
    if (!focused) return;
    const onPointerDown = (event: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(event.target as Node)) {
        setFocused(false);
        setDismissed(true);
      }
    };
    document.addEventListener('mousedown', onPointerDown);
    return () => document.removeEventListener('mousedown', onPointerDown);
  }, [focused]);

  const handleInput = (next: string) => {
    setDismissed(false);
    setHighlight(-1);
    onChange(next);
  };

  const handleClear = () => {
    setDismissed(false);
    setHighlight(-1);
    onChange('');
    inputRef.current?.focus();
  };

  const pick = (text: string) => {
    setDismissed(true);
    setHighlight(-1);
    onChange(text);
    inputRef.current?.blur();
  };

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setDismissed(true);
    setHighlight(-1);
    onSubmit();
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'Escape') {
      if (showDropdown) {
        event.preventDefault();
        setDismissed(true);
        setHighlight(-1);
      }
      return;
    }
    if (!showDropdown || items.length === 0) return;

    if (event.key === 'ArrowDown') {
      event.preventDefault();
      setHighlight((current) => (current + 1) % items.length);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      setHighlight((current) => (current <= 0 ? items.length - 1 : current - 1));
    } else if (event.key === 'Enter') {
      const picked = highlight >= 0 ? items[highlight] : undefined;
      if (picked) {
        event.preventDefault();
        pick(picked.text);
      }
    }
  };

  return (
    <div ref={containerRef} className="relative">
      <form role="search" onSubmit={handleSubmit}>
        <div
          className={cn(
            'relative flex items-center rounded-2xl border bg-ink-card/90 shadow-lift backdrop-blur-xl transition-all duration-200',
            focused
              ? 'border-brand/55 ring-2 ring-brand/15'
              : 'border-white/[0.1] hover:border-white/20',
          )}
        >
          <Search
            className="pointer-events-none absolute left-4 h-5 w-5 text-copy-muted sm:left-5"
            aria-hidden="true"
          />
          <input
            ref={inputRef}
            type="text"
            inputMode="search"
            enterKeyHint="search"
            autoComplete="off"
            autoCorrect="off"
            autoCapitalize="off"
            spellCheck={false}
            value={value}
            onChange={(event) => handleInput(event.target.value)}
            onFocus={() => {
              setFocused(true);
              setDismissed(false);
            }}
            onBlur={() => setFocused(false)}
            onKeyDown={handleKeyDown}
            placeholder="Search movies, series, anime…"
            aria-label="Search movies, series, anime"
            role="combobox"
            aria-expanded={showDropdown}
            aria-autocomplete="list"
            aria-controls="search-suggestions-list"
            className="h-14 w-full rounded-2xl bg-transparent pl-12 pr-24 text-base text-white placeholder:text-copy-muted focus:outline-none sm:pl-14 sm:text-lg"
          />
          <div className="absolute right-3 flex items-center gap-1.5 sm:right-4">
            {fetching ? (
              <Loader2 className="h-4 w-4 animate-spin text-brand" aria-hidden="true" />
            ) : null}
            {value ? (
              <button
                type="button"
                aria-label="Clear search"
                onClick={handleClear}
                className="inline-flex h-8 w-8 items-center justify-center rounded-full text-copy-secondary transition-colors hover:bg-white/10 hover:text-white"
              >
                <X className="h-4 w-4" aria-hidden="true" />
              </button>
            ) : null}
          </div>
        </div>
        <span className="sr-only" role="status">
          {fetching ? 'Searching…' : ''}
        </span>
      </form>

      {showDropdown ? (
        <div
          id="search-suggestions-list"
          role="listbox"
          aria-label="Search suggestions"
          className="absolute inset-x-0 top-full z-50 mt-2 overflow-hidden rounded-xl border border-white/[0.08] bg-ink-card/95 p-1.5 text-left shadow-lift backdrop-blur-xl"
        >
          {items.length > 0 ? (
            items.map((item, index) => {
              const active = index === highlight;
              return (
                <button
                  key={`${item.recent ? 'recent' : 'suggestion'}:${item.text}`}
                  type="button"
                  role="option"
                  aria-selected={active}
                  tabIndex={-1}
                  onMouseEnter={() => setHighlight(index)}
                  onMouseDown={(event) => event.preventDefault()}
                  onClick={() => pick(item.text)}
                  className={cn(
                    'flex w-full items-center gap-3 rounded-lg px-3 py-2.5 text-left text-sm transition-colors',
                    active
                      ? 'bg-white/[0.08] text-white'
                      : 'text-copy-secondary hover:bg-white/[0.05] hover:text-white',
                  )}
                >
                  {item.recent ? (
                    <Clock className="h-4 w-4 shrink-0 text-copy-muted" aria-hidden="true" />
                  ) : (
                    <Search className="h-4 w-4 shrink-0 text-copy-muted" aria-hidden="true" />
                  )}
                  <span className="min-w-0 flex-1 truncate">{item.text}</span>
                  {item.recent ? (
                    <span className="shrink-0 text-[0.62rem] font-semibold uppercase tracking-[0.14em] text-copy-muted">
                      Recent
                    </span>
                  ) : null}
                </button>
              );
            })
          ) : (
            <div className="px-3 py-2.5">
              <Spinner label="Looking up suggestions…" />
            </div>
          )}
        </div>
      ) : null}
    </div>
  );
}
