import { useCallback, useEffect, useMemo } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  AlertTriangle,
  ArrowRight,
  Clock,
  Film,
  Loader2,
  MonitorPlay,
  SearchX,
  Sparkles,
  X,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import type { MediaSummary } from '@/types/api';
import { api, errorMessage } from '@/lib/api';
import { cn } from '@/lib/utils';
import { useDebounce } from '@/hooks/useDebounce';
import { toast } from '@/stores/uiStore';
import { SearchBox } from '@/components/search/SearchBox';
import { MediaGrid } from '@/components/media/MediaGrid';
import { Button } from '@/components/ui/Button';
import { SelectInput } from '@/components/ui/Field';
import { Tabs, type TabItem } from '@/components/ui/Tabs';
import {
  EmptyState,
  ErrorState,
  InlineNotice,
  PosterGridSkeleton,
  Skeleton,
} from '@/components/ui/States';
import {
  MIN_RATING_OPTIONS,
  buildYearOptions,
  isYearLabel,
  parseMinRating,
} from '@/components/discover/filters';

type TypePill = 'all' | 'movie' | 'series' | 'anime';

const TYPE_PILLS: TabItem<TypePill>[] = [
  { value: 'all', label: 'All' },
  { value: 'movie', label: 'Movies', icon: <Film className="h-3.5 w-3.5" aria-hidden="true" /> },
  { value: 'series', label: 'Series', icon: <MonitorPlay className="h-3.5 w-3.5" aria-hidden="true" /> },
  { value: 'anime', label: 'Anime', icon: <Sparkles className="h-3.5 w-3.5" aria-hidden="true" /> },
];

const QUICK_LINKS: { to: string; label: string; description: string; icon: LucideIcon }[] = [
  { to: '/movies', label: 'Movies', description: 'Feature films across your catalogs', icon: Film },
  { to: '/series', label: 'Series', description: 'Shows, seasons and episodes', icon: MonitorPlay },
  { to: '/anime', label: 'Anime', description: 'Animated films and series', icon: Sparkles },
];

function parseTypePill(raw: string | null): TypePill {
  if (!raw) return 'all';
  const parts = raw
    .split(',')
    .map((part) => part.trim().toLowerCase())
    .filter(Boolean);
  const hasAnime = parts.includes('anime');
  if (hasAnime) return 'anime';
  const hasMovie = parts.some((p) => p === 'movie' || p === 'movies');
  const hasSeries = parts.some((p) => p === 'series' || p === 'tv');
  if (hasMovie && hasSeries) return 'all';
  if (hasMovie) return 'movie';
  if (hasSeries) return 'series';
  return 'all';
}

function dedupeResults(list: MediaSummary[]): MediaSummary[] {
  const seen = new Set<string>();
  const out: MediaSummary[] = [];
  for (const item of list) {
    const key = `${item.type}:${item.id}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(item);
  }
  return out;
}

export default function SearchPage() {
  const queryClient = useQueryClient();
  const [searchParams, setSearchParams] = useSearchParams();

  const q = searchParams.get('q') ?? '';
  const trimmedQ = q.trim();
  const typePill = parseTypePill(searchParams.get('types'));
  const genre = searchParams.get('genres') ?? '';
  const year = searchParams.get('year') ?? '';
  const minRating = parseMinRating(searchParams.get('minRating'));

  const updateParams = useCallback(
    (mutate: (next: URLSearchParams) => void) => {
      setSearchParams(
        (prev) => {
          const next = new URLSearchParams(prev);
          mutate(next);
          return next;
        },
        { replace: true },
      );
    },
    [setSearchParams],
  );

  const setQueryValue = useCallback(
    (value: string) => {
      updateParams((next) => {
        if (value) next.set('q', value);
        else next.delete('q');
      });
    },
    [updateParams],
  );

  const setTypePill = (value: TypePill) => {
    updateParams((next) => {
      if (value === 'all') next.delete('types');
      else next.set('types', value);
    });
  };

  const setGenre = (value: string) => {
    updateParams((next) => {
      if (value) next.set('genres', value);
      else next.delete('genres');
    });
  };

  const setYear = (value: string) => {
    updateParams((next) => {
      if (value) next.set('year', value);
      else next.delete('year');
    });
  };

  const setMinRating = (value: string) => {
    updateParams((next) => {
      if (value) next.set('minRating', value);
      else next.delete('minRating');
    });
  };

  const clearFilters = () => {
    updateParams((next) => {
      next.delete('types');
      next.delete('genres');
      next.delete('year');
      next.delete('minRating');
    });
  };

  const debouncedQ = useDebounce(trimmedQ, 350);
  const searching = debouncedQ.length > 0;

  // Anime pill: query series catalogs and include the Animation genre; when a
  // genre is also chosen both are sent so the backend applies its own logic.
  const searchTypes = useMemo<string[] | undefined>(() => {
    if (typePill === 'all') return undefined;
    return typePill === 'anime' ? ['series'] : [typePill];
  }, [typePill]);

  const searchGenres = useMemo<string[] | undefined>(() => {
    const out: string[] = [];
    if (genre) out.push(genre);
    if (typePill === 'anime' && !out.some((g) => g.toLowerCase() === 'animation')) {
      out.push('Animation');
    }
    return out.length > 0 ? out : undefined;
  }, [genre, typePill]);

  const minRatingNum = minRating ? Number(minRating) : null;

  const searchQuery = useQuery({
    queryKey: [
      'search',
      {
        q: debouncedQ,
        types: searchTypes ?? [],
        genres: searchGenres ?? [],
        year,
        minRating: minRatingNum,
      },
    ],
    queryFn: () =>
      api.search.query({
        q: debouncedQ,
        types: searchTypes,
        genres: searchGenres,
        year: year || undefined,
        minRating: minRatingNum ?? undefined,
      }),
    enabled: searching,
    staleTime: 60_000,
    placeholderData: (prev) => prev,
  });

  const historyQuery = useQuery({
    queryKey: ['search-history'],
    queryFn: () => api.search.history(),
    staleTime: 30_000,
  });

  const catalogsQuery = useQuery({
    queryKey: ['catalogs'],
    queryFn: () => api.catalog.list(),
    staleTime: 5 * 60_000,
  });

  const removeHistory = useMutation({
    mutationFn: (value: string) => api.search.removeHistory(value),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['search-history'] });
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const clearHistory = useMutation({
    mutationFn: () => api.search.clearHistory(),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['search-history'] });
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  // The backend records history when a search runs; refresh the local list.
  useEffect(() => {
    if (searchQuery.isSuccess && !searchQuery.isPlaceholderData) {
      void queryClient.invalidateQueries({ queryKey: ['search-history'] });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- dataUpdatedAt marks each successful fetch
  }, [searchQuery.isSuccess, searchQuery.isPlaceholderData, searchQuery.dataUpdatedAt, queryClient]);

  const allGenres = useMemo(() => {
    const seen = new Map<string, string>();
    for (const catalog of catalogsQuery.data ?? []) {
      for (const raw of catalog.genres ?? []) {
        const g = raw.trim();
        if (!g || isYearLabel(g)) continue;
        const key = g.toLowerCase();
        if (!seen.has(key)) seen.set(key, g);
      }
    }
    return [...seen.values()].sort((a, b) => a.localeCompare(b));
  }, [catalogsQuery.data]);

  const genreOptions = useMemo(() => {
    const options = [
      { value: '', label: 'All genres' },
      ...allGenres.map((g) => ({ value: g, label: g })),
    ];
    if (genre && !allGenres.some((g) => g.toLowerCase() === genre.toLowerCase())) {
      options.push({ value: genre, label: genre });
    }
    return options;
  }, [allGenres, genre]);

  const yearOptions = useMemo(() => buildYearOptions(year), [year]);

  const recentQueries = useMemo(
    () => (historyQuery.data ?? []).map((entry) => entry.query),
    [historyQuery.data],
  );
  const recentForDisplay = recentQueries.slice(0, 12);
  const browseGenres = allGenres.slice(0, 24);

  const results = useMemo(
    () => dedupeResults(searchQuery.data?.results ?? []),
    [searchQuery.data],
  );
  const resultData = searchQuery.data;
  const showingPlaceholder = searchQuery.isPlaceholderData;
  const total = resultData?.total ?? results.length;
  const sectionsWithResults = (resultData?.sections ?? []).filter(
    (section) => section.items.length > 0,
  );
  const showAcrossCatalogs =
    !showingPlaceholder && sectionsWithResults.length > 1 && results.length > 0;

  const activeFilterCount =
    (typePill !== 'all' ? 1 : 0) +
    (genre ? 1 : 0) +
    (year ? 1 : 0) +
    (minRating ? 1 : 0);

  const summaryParts: string[] = [];
  if (typePill !== 'all') {
    summaryParts.push(
      typePill === 'movie' ? 'Movies' : typePill === 'series' ? 'Series' : 'Anime',
    );
  }
  if (genre) summaryParts.push(genre);
  if (year) summaryParts.push(year);
  if (minRating) summaryParts.push(`${minRating}+ rating`);

  const handleSubmit = () => {
    if (!searching) return;
    if (debouncedQ === trimmedQ) void searchQuery.refetch();
  };

  const fetchingInput =
    searchQuery.isFetching || (trimmedQ.length > 0 && trimmedQ !== debouncedQ);

  return (
    <div className="relative">
      <div
        className="pointer-events-none absolute inset-x-0 top-0 -z-10 h-[540px] overflow-hidden"
        aria-hidden="true"
      >
        <div className="absolute -top-52 left-1/2 h-[480px] w-[860px] -translate-x-1/2 rounded-full bg-brand/[0.09] blur-[150px]" />
        <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_top,rgba(255,255,255,0.04),transparent_60%)]" />
      </div>

      <div className="container-page pb-20 pt-28 sm:pt-32">
        <section className="mx-auto max-w-3xl text-center">
          <p className="eyebrow">Search</p>
          <h1 className="mt-2 font-display text-[2rem] font-extrabold leading-[1.02] tracking-[-0.03em] text-white sm:text-[2.75rem]">
            Find something to watch
          </h1>
          <p className="mx-auto mt-3 max-w-xl text-sm leading-relaxed text-copy-secondary sm:text-[0.95rem]">
            Search movies, series and anime across every catalog your add-ons expose.
          </p>

          <div className="relative z-30 mx-auto mt-7 max-w-2xl">
            <SearchBox
              value={q}
              onChange={setQueryValue}
              onSubmit={handleSubmit}
              fetching={fetchingInput}
              recent={recentQueries}
            />
          </div>

          <div className="mx-auto mt-6 flex max-w-5xl flex-col items-stretch gap-3 lg:flex-row lg:items-center lg:justify-center">
            <div className="flex justify-center">
              <Tabs items={TYPE_PILLS} value={typePill} onChange={setTypePill} variant="pill" />
            </div>
            <div className="flex flex-wrap items-center justify-center gap-2.5">
              <div className="w-full sm:w-auto">
                <SelectInput
                  aria-label="Filter by genre"
                  value={genre}
                  onChange={(event) => setGenre(event.target.value)}
                  options={genreOptions}
                  className="h-10 w-full sm:w-[10.5rem]"
                />
              </div>
              <div className="w-full sm:w-auto">
                <SelectInput
                  aria-label="Filter by year"
                  value={year}
                  onChange={(event) => setYear(event.target.value)}
                  options={yearOptions}
                  className="h-10 w-full sm:w-[8.5rem]"
                />
              </div>
              <div className="w-full sm:w-auto">
                <SelectInput
                  aria-label="Minimum rating"
                  value={minRating}
                  onChange={(event) => setMinRating(event.target.value)}
                  options={MIN_RATING_OPTIONS}
                  className="h-10 w-full sm:w-[9.25rem]"
                />
              </div>
              {activeFilterCount > 0 ? (
                <Button
                  variant="ghost"
                  size="sm"
                  icon={<X className="h-3.5 w-3.5" />}
                  onClick={clearFilters}
                >
                  Clear filters
                </Button>
              ) : null}
            </div>
          </div>
        </section>

        <section className="mt-10 sm:mt-12">
          {!searching ? (
            <div className="mx-auto max-w-5xl space-y-10">
              <section aria-labelledby="recent-searches-heading">
                <div className="mb-3.5 flex items-center justify-between gap-3">
                  <h2
                    id="recent-searches-heading"
                    className="font-display text-lg font-bold tracking-[-0.01em] text-white"
                  >
                    Recent searches
                  </h2>
                  {recentQueries.length > 0 ? (
                    <Button
                      variant="ghost"
                      size="sm"
                      loading={clearHistory.isPending}
                      onClick={() => clearHistory.mutate()}
                    >
                      Clear
                    </Button>
                  ) : null}
                </div>
                {historyQuery.isPending ? (
                  <div className="flex flex-wrap gap-2">
                    {Array.from({ length: 4 }).map((_, index) => (
                      <Skeleton key={index} className="h-8 w-28 rounded-full" />
                    ))}
                  </div>
                ) : historyQuery.isError ? (
                  <p className="text-sm text-copy-secondary">
                    Couldn't load recent searches.{' '}
                    <button
                      type="button"
                      onClick={() => void historyQuery.refetch()}
                      className="font-semibold text-white underline-offset-2 hover:underline"
                    >
                      Try again
                    </button>
                  </p>
                ) : recentForDisplay.length === 0 ? (
                  <p className="text-sm text-copy-muted">Your searches will appear here.</p>
                ) : (
                  <div className="flex flex-wrap gap-2">
                    {recentForDisplay.map((entry, index) => (
                      <span
                        key={`${entry}-${index}`}
                        className="inline-flex items-center gap-1 rounded-full border border-white/[0.08] bg-white/[0.03] py-1 pl-3 pr-1 text-sm text-copy-secondary transition-colors hover:border-white/20 hover:text-white"
                      >
                        <Clock className="h-3.5 w-3.5 shrink-0 text-copy-muted" aria-hidden="true" />
                        <button
                          type="button"
                          onClick={() => setQueryValue(entry)}
                          className="max-w-[16rem] truncate px-0.5 py-1 text-left font-medium"
                        >
                          {entry}
                        </button>
                        <button
                          type="button"
                          aria-label={`Remove ${entry} from recent searches`}
                          disabled={removeHistory.isPending}
                          onClick={() => removeHistory.mutate(entry)}
                          className="inline-flex h-6 w-6 items-center justify-center rounded-full text-copy-muted transition-colors hover:bg-white/10 hover:text-white disabled:opacity-50"
                        >
                          <X className="h-3.5 w-3.5" aria-hidden="true" />
                        </button>
                      </span>
                    ))}
                  </div>
                )}
              </section>

              <section aria-labelledby="browse-genre-heading">
                <h2
                  id="browse-genre-heading"
                  className="mb-3.5 font-display text-lg font-bold tracking-[-0.01em] text-white"
                >
                  Browse by genre
                </h2>
                {catalogsQuery.isPending ? (
                  <div className="flex flex-wrap gap-2">
                    {Array.from({ length: 10 }).map((_, index) => (
                      <Skeleton key={index} className="h-8 w-24 rounded-full" />
                    ))}
                  </div>
                ) : catalogsQuery.isError && !catalogsQuery.data ? (
                  <p className="text-sm text-copy-secondary">
                    Couldn't load genres.{' '}
                    <button
                      type="button"
                      onClick={() => void catalogsQuery.refetch()}
                      className="font-semibold text-white underline-offset-2 hover:underline"
                    >
                      Try again
                    </button>
                  </p>
                ) : browseGenres.length === 0 ? (
                  <p className="text-sm text-copy-muted">
                    Genres will appear here once an add-on exposes catalog genres.
                  </p>
                ) : (
                  <div className="flex flex-wrap gap-2">
                    {browseGenres.map((g) => (
                      <Link
                        key={g}
                        to={`/discover?${new URLSearchParams({ type: 'movie', genre: g }).toString()}`}
                        className="inline-flex items-center gap-1.5 rounded-full border border-white/[0.08] bg-white/[0.03] px-3.5 py-1.5 text-sm text-copy-secondary transition-colors hover:border-white/20 hover:bg-white/[0.06] hover:text-white"
                      >
                        {g}
                      </Link>
                    ))}
                  </div>
                )}
              </section>

              <section aria-labelledby="quick-links-heading">
                <h2
                  id="quick-links-heading"
                  className="mb-3.5 font-display text-lg font-bold tracking-[-0.01em] text-white"
                >
                  Quick links
                </h2>
                <div className="grid gap-3 sm:grid-cols-3">
                  {QUICK_LINKS.map((link) => {
                    const LinkIcon = link.icon;
                    return (
                      <Link
                        key={link.to}
                        to={link.to}
                        className="group flex items-center gap-3.5 rounded-xl border border-white/[0.07] bg-white/[0.025] p-4 transition-all duration-200 hover:border-white/[0.16] hover:bg-white/[0.05]"
                      >
                        <span className="inline-flex h-11 w-11 shrink-0 items-center justify-center rounded-lg bg-white/[0.06] text-white/90 transition-colors group-hover:bg-brand/15 group-hover:text-[#ff6b72]">
                          <LinkIcon className="h-5 w-5" aria-hidden="true" />
                        </span>
                        <span className="min-w-0">
                          <span className="block font-display text-base font-bold text-white">
                            {link.label}
                          </span>
                          <span className="mt-0.5 block text-xs text-copy-muted">
                            {link.description}
                          </span>
                        </span>
                        <ArrowRight
                          className="ml-auto h-4 w-4 shrink-0 text-copy-muted transition-all duration-200 group-hover:translate-x-0.5 group-hover:text-white"
                          aria-hidden="true"
                        />
                      </Link>
                    );
                  })}
                </div>
              </section>
            </div>
          ) : (
            <div>
              <div className="mb-5 flex flex-wrap items-end justify-between gap-x-4 gap-y-2">
                <div className="min-w-0">
                  <p className="eyebrow">Search results</p>
                  <h2 className="mt-1.5 break-words font-display text-xl font-bold tracking-[-0.02em] text-white sm:text-2xl">
                    Results for “{debouncedQ}”
                  </h2>
                  <div className="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-copy-secondary">
                    {showingPlaceholder ? (
                      <span className="inline-flex items-center gap-2 text-copy-muted">
                        <Loader2 className="h-3.5 w-3.5 animate-spin text-brand" aria-hidden="true" />
                        Searching…
                      </span>
                    ) : (
                      <>
                        <span>
                          {total} {total === 1 ? 'result' : 'results'}
                        </span>
                        {summaryParts.length > 0 ? (
                          <span className="text-copy-muted">· {summaryParts.join(' · ')}</span>
                        ) : null}
                      </>
                    )}
                  </div>
                  {showAcrossCatalogs ? (
                    <p className="mt-1 text-xs text-copy-muted">
                      Across {sectionsWithResults.length} catalogs
                    </p>
                  ) : null}
                </div>
                {activeFilterCount > 0 ? (
                  <Button
                    variant="secondary"
                    size="sm"
                    icon={<X className="h-3.5 w-3.5" />}
                    onClick={clearFilters}
                  >
                    Clear filters
                  </Button>
                ) : null}
              </div>

              {!showingPlaceholder && resultData && resultData.warnings.length > 0 ? (
                <InlineNotice tone="warning" className="mb-5">
                  <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
                  <ul className="min-w-0 list-inside list-disc space-y-0.5">
                    {resultData.warnings.slice(0, 4).map((warning, index) => (
                      <li key={`${warning}-${index}`}>{warning}</li>
                    ))}
                  </ul>
                </InlineNotice>
              ) : null}

              {searchQuery.isPending ? (
                <div aria-busy="true" aria-label="Searching">
                  <PosterGridSkeleton count={12} />
                </div>
              ) : searchQuery.isError ? (
                <ErrorState
                  title="Search failed"
                  message={errorMessage(searchQuery.error)}
                  onRetry={() => void searchQuery.refetch()}
                />
              ) : results.length === 0 ? (
                <EmptyState
                  icon={SearchX}
                  title={`No matches for “${debouncedQ}”`}
                  description={
                    activeFilterCount > 0
                      ? 'Try checking the spelling, using fewer words, or clearing your filters to widen the search.'
                      : 'Try checking the spelling, using fewer words, or searching for a different title.'
                  }
                  action={
                    activeFilterCount > 0 ? (
                      <Button
                        variant="secondary"
                        icon={<X className="h-4 w-4" />}
                        onClick={clearFilters}
                      >
                        Clear filters
                      </Button>
                    ) : (
                      <Button
                        variant="secondary"
                        icon={<X className="h-4 w-4" />}
                        onClick={() => setQueryValue('')}
                      >
                        Clear search
                      </Button>
                    )
                  }
                />
              ) : (
                <div
                  className={cn(
                    'transition-opacity duration-200',
                    showingPlaceholder && 'pointer-events-none opacity-40',
                  )}
                >
                  <MediaGrid items={results} />
                </div>
              )}
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
