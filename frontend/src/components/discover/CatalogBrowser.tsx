import { useCallback, useEffect, useMemo, type ReactNode } from 'react';
import { useNavigate, useSearchParams } from 'react-router-dom';
import { useInfiniteQuery, useQuery } from '@tanstack/react-query';
import {
  ArrowRight,
  Clapperboard,
  Film,
  Loader2,
  MonitorPlay,
  Puzzle,
  RefreshCw,
  SlidersHorizontal,
  Sparkles,
  X,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import type { CatalogDef, MediaSummary } from '@/types/api';
import { api, errorMessage } from '@/lib/api';
import { cn } from '@/lib/utils';
import { useDebounce } from '@/hooks/useDebounce';
import { MediaGrid } from '@/components/media/MediaGrid';
import { Button } from '@/components/ui/Button';
import { SelectInput } from '@/components/ui/Field';
import {
  EmptyState,
  ErrorState,
  InlineNotice,
  PosterGridSkeleton,
  Skeleton,
} from '@/components/ui/States';
import { MIN_RATING_OPTIONS, buildYearOptions, parseMinRating } from './filters';

export type CatalogBrowserMode = 'all' | 'movies' | 'series' | 'anime';
type CatalogType = 'movie' | 'series' | 'anime';

export interface CatalogBrowserProps {
  mode: CatalogBrowserMode;
  header?: ReactNode;
  eyebrow?: string;
  title: string;
  description: string;
}

const TYPE_OPTIONS: { value: CatalogType; label: string; icon: LucideIcon }[] = [
  { value: 'movie', label: 'Movies', icon: Film },
  { value: 'series', label: 'Series', icon: MonitorPlay },
  { value: 'anime', label: 'Anime', icon: Sparkles },
];

const TYPE_NOUN: Record<CatalogType, string> = {
  movie: 'movie',
  series: 'series',
  anime: 'anime',
};

function parseTypeParam(value: string | null): CatalogType | null {
  if (!value) return null;
  const v = value.trim().toLowerCase();
  if (v === 'movie' || v === 'movies') return 'movie';
  if (v === 'series') return 'series';
  if (v === 'anime') return 'anime';
  return null;
}

function fixedTypeForMode(mode: Exclude<CatalogBrowserMode, 'all'>): CatalogType {
  if (mode === 'movies') return 'movie';
  if (mode === 'series') return 'series';
  return 'anime';
}

function catalogKey(catalog: CatalogDef): string {
  return `${catalog.type}::${catalog.addonId}::${catalog.id}`;
}

function dedupeCatalogs(list: CatalogDef[]): CatalogDef[] {
  const seen = new Set<string>();
  const out: CatalogDef[] = [];
  for (const catalog of list) {
    const key = catalogKey(catalog);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(catalog);
  }
  return out;
}

/**
 * Catalogs available for an effective type. Anime prefers dedicated
 * `anime` catalogs from the add-ons and otherwise falls back to `series`
 * catalogs with a forced Animation genre.
 */
function catalogsForType(all: CatalogDef[], activeType: CatalogType): CatalogDef[] {
  const unique = dedupeCatalogs(all);
  if (activeType === 'movie') return unique.filter((c) => c.type === 'movie');
  if (activeType === 'series') return unique.filter((c) => c.type === 'series');
  const nativeAnime = unique.filter((c) => c.type === 'anime');
  if (nativeAnime.length > 0) return nativeAnime;
  return unique.filter((c) => c.type === 'series');
}

/**
 * Forced genre for the anime view over a regular series catalog.
 * Dedicated anime catalogs need no coercion. Otherwise prefer the catalog's
 * own label for "Animation", falling back to "Anime" or "Animation".
 */
function forcedGenreFor(catalog: CatalogDef, activeType: CatalogType): string | null {
  if (activeType !== 'anime' || catalog.type === 'anime') return null;
  const genres = catalog.genres.map((g) => g.trim()).filter(Boolean);
  const animation = genres.find((g) => g.toLowerCase() === 'animation');
  if (animation) return animation;
  const anime = genres.find((g) => g.toLowerCase() === 'anime');
  if (anime) return anime;
  return 'Animation';
}

function CatalogLoading() {
  return (
    <div className="mt-8" aria-busy="true" aria-label="Loading catalog">
      <div className="flex gap-2 overflow-hidden">
        {Array.from({ length: 5 }).map((_, index) => (
          <Skeleton key={index} className="h-9 w-32 shrink-0 rounded-full" />
        ))}
      </div>
      <div className="mt-5 flex flex-wrap gap-2.5 rounded-xl border border-white/[0.06] bg-white/[0.02] p-3">
        <Skeleton className="h-10 w-full rounded-md sm:w-[11rem]" />
        <Skeleton className="h-10 w-full rounded-md sm:w-[8.75rem]" />
        <Skeleton className="h-10 w-full rounded-md sm:w-[9.5rem]" />
      </div>
      <div className="mt-7">
        <PosterGridSkeleton count={18} />
      </div>
    </div>
  );
}

export function CatalogBrowser({ mode, header, eyebrow, title, description }: CatalogBrowserProps) {
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();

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

  const urlType = parseTypeParam(searchParams.get('type'));
  const activeType: CatalogType = mode === 'all' ? (urlType ?? 'movie') : fixedTypeForMode(mode);

  const urlCatalogId = searchParams.get('catalogId') ?? '';
  const urlAddonId = searchParams.get('addonId') ?? '';
  const urlGenre = searchParams.get('genre') ?? '';
  const urlYear = searchParams.get('year') ?? '';
  const urlMinRating = parseMinRating(searchParams.get('minRating'));

  // Filter selects are debounced so fast successive changes do not fire a
  // request per keystroke; type/catalog switches apply immediately.
  const debouncedGenre = useDebounce(urlGenre, 250);
  const debouncedYear = useDebounce(urlYear, 250);
  const debouncedMinRating = useDebounce(urlMinRating, 250);

  const catalogsQuery = useQuery({
    queryKey: ['catalogs'],
    queryFn: () => api.catalog.list(),
    staleTime: 5 * 60_000,
  });

  const allCatalogs = useMemo(() => catalogsQuery.data ?? [], [catalogsQuery.data]);
  const typeCatalogs = useMemo(() => catalogsForType(allCatalogs, activeType), [allCatalogs, activeType]);

  const selectedCatalog = useMemo<CatalogDef | null>(() => {
    if (typeCatalogs.length === 0) return null;
    if (urlCatalogId) {
      const match = typeCatalogs.find(
        (c) => c.id === urlCatalogId && (urlAddonId ? c.addonId === urlAddonId : true),
      );
      if (match) return match;
    }
    return typeCatalogs.find((c) => c.id === 'top') ?? typeCatalogs[0] ?? null;
  }, [typeCatalogs, urlCatalogId, urlAddonId]);

  // Keep the URL canonical: default selection, addonId and (in Discover mode)
  // the type param are written back once catalogs are known. `replace` keeps
  // the history clean.
  useEffect(() => {
    if (catalogsQuery.isPending || catalogsQuery.isError) return;
    if (!selectedCatalog) return;
    const needsType = mode === 'all' && searchParams.get('type') !== activeType;
    const needsCatalog =
      searchParams.get('catalogId') !== selectedCatalog.id ||
      searchParams.get('addonId') !== selectedCatalog.addonId;
    if (!needsType && !needsCatalog) return;
    updateParams((next) => {
      if (mode === 'all') next.set('type', activeType);
      next.set('catalogId', selectedCatalog.id);
      next.set('addonId', selectedCatalog.addonId);
    });
  }, [
    catalogsQuery.isPending,
    catalogsQuery.isError,
    mode,
    activeType,
    selectedCatalog,
    searchParams,
    updateParams,
  ]);

  const handleTypeChange = (nextType: CatalogType) => {
    if (nextType === activeType) return;
    updateParams((next) => {
      next.set('type', nextType);
      next.delete('catalogId');
      next.delete('addonId');
      next.delete('genre');
    });
  };

  const handleSelectCatalog = (catalog: CatalogDef) => {
    if (selectedCatalog && catalogKey(selectedCatalog) === catalogKey(catalog)) return;
    updateParams((next) => {
      next.set('catalogId', catalog.id);
      next.set('addonId', catalog.addonId);
      next.delete('genre');
    });
  };

  const handleGenreChange = (value: string) => {
    updateParams((next) => {
      if (value) next.set('genre', value);
      else next.delete('genre');
    });
  };

  const handleYearChange = (value: string) => {
    updateParams((next) => {
      if (value) next.set('year', value);
      else next.delete('year');
    });
  };

  const handleMinRatingChange = (value: string) => {
    updateParams((next) => {
      if (value) next.set('minRating', value);
      else next.delete('minRating');
    });
  };

  const clearFilters = () => {
    updateParams((next) => {
      next.delete('genre');
      next.delete('year');
      next.delete('minRating');
    });
  };

  const hasActiveFilters = Boolean(urlGenre || urlYear || urlMinRating);
  const settling =
    debouncedGenre !== urlGenre || debouncedYear !== urlYear || debouncedMinRating !== urlMinRating;

  const forcedGenre = selectedCatalog ? forcedGenreFor(selectedCatalog, activeType) : null;
  const isNativeAnime = activeType === 'anime' && selectedCatalog?.type === 'anime';
  const queryType: string = activeType === 'anime' ? (isNativeAnime ? 'anime' : 'series') : activeType;

  // Backend applies the first genre to the catalog and filters the rest
  // locally. In anime mode over a series catalog: forced genre alone when no
  // user genre is picked; otherwise the user's genre goes first so the
  // catalog applies it, with the forced genre kept alongside.
  const queryGenres = useMemo(() => {
    const out: string[] = [];
    if (forcedGenre) {
      if (debouncedGenre) {
        out.push(debouncedGenre);
        if (debouncedGenre.toLowerCase() !== forcedGenre.toLowerCase()) out.push(forcedGenre);
      } else {
        out.push(forcedGenre);
      }
    } else if (debouncedGenre) {
      out.push(debouncedGenre);
    }
    return out;
  }, [forcedGenre, debouncedGenre]);

  const debouncedRatingNum = debouncedMinRating ? Number(debouncedMinRating) : null;

  const discoverQuery = useInfiniteQuery({
    queryKey: [
      'discover',
      {
        type: queryType,
        catalogId: selectedCatalog?.id ?? '',
        addonId: selectedCatalog?.addonId ?? '',
        genres: queryGenres,
        year: debouncedYear,
        minRating: debouncedRatingNum,
      },
    ] as const,
    enabled: selectedCatalog !== null,
    queryFn: ({ pageParam }) => {
      if (!selectedCatalog) return Promise.reject(new Error('No catalog selected'));
      return api.catalog.discover({
        type: queryType,
        catalogId: selectedCatalog.id,
        addonId: selectedCatalog.addonId,
        skip: pageParam,
        genres: queryGenres.length > 0 ? queryGenres : undefined,
        year: debouncedYear || undefined,
        minRating: debouncedRatingNum ?? undefined,
      });
    },
    initialPageParam: 0,
    // Backend echoes the requested skip; advance by the returned items count.
    getNextPageParam: (lastPage) =>
      lastPage.hasMore && lastPage.items.length > 0
        ? lastPage.skip + lastPage.items.length
        : undefined,
    staleTime: 60_000,
  });

  const items = useMemo<MediaSummary[]>(() => {
    const pages = discoverQuery.data?.pages ?? [];
    const seen = new Set<string>();
    const out: MediaSummary[] = [];
    for (const page of pages) {
      for (const item of page.items) {
        const key = `${item.type}:${item.id}`;
        if (seen.has(key)) continue;
        seen.add(key);
        out.push(item);
      }
    }
    return out;
  }, [discoverQuery.data]);

  const genreOptions = useMemo(() => {
    const options: { value: string; label: string }[] = [{ value: '', label: 'All genres' }];
    const seen = new Set<string>(['']);
    if (selectedCatalog) {
      for (const raw of selectedCatalog.genres) {
        const g = raw.trim();
        if (!g || seen.has(g.toLowerCase())) continue;
        seen.add(g.toLowerCase());
        options.push({ value: g, label: g });
      }
    }
    if (activeType === 'anime' && !seen.has('animation')) {
      seen.add('animation');
      options.push({ value: 'Animation', label: 'Animation' });
    }
    if (urlGenre && !seen.has(urlGenre.toLowerCase())) {
      options.push({ value: urlGenre, label: urlGenre });
    }
    return options;
  }, [selectedCatalog, activeType, urlGenre]);

  const yearOptions = useMemo(() => buildYearOptions(urlYear), [urlYear]);

  const headerBlock = (
    <header className="max-w-3xl">
      {eyebrow ? <p className="eyebrow">{eyebrow}</p> : null}
      <h1 className="mt-2 font-display text-[2rem] font-extrabold leading-[1.02] tracking-[-0.03em] text-white sm:text-[2.55rem]">
        {title}
      </h1>
      <p className="mt-3 max-w-2xl text-[0.95rem] leading-relaxed text-copy-secondary">{description}</p>
      {header ? <div className="mt-5">{header}</div> : null}
    </header>
  );

  const typeSwitcher =
    mode === 'all' ? (
      <div
        role="tablist"
        aria-label="Catalog type"
        className="scrollbar-none mt-6 inline-flex max-w-full items-center gap-1 overflow-x-auto rounded-xl border border-white/[0.08] bg-ink-soft/90 p-1"
      >
        {TYPE_OPTIONS.map((option) => {
          const OptionIcon = option.icon;
          const active = option.value === activeType;
          return (
            <button
              key={option.value}
              type="button"
              role="tab"
              aria-selected={active}
              onClick={() => handleTypeChange(option.value)}
              className={cn(
                'inline-flex shrink-0 items-center gap-2 rounded-lg px-4 py-2 text-sm font-semibold transition-all duration-200',
                active
                  ? 'bg-white/[0.1] text-white shadow-[inset_0_0_0_1px_rgba(255,255,255,0.08)]'
                  : 'text-copy-secondary hover:bg-white/[0.04] hover:text-white',
              )}
            >
              <OptionIcon
                className={cn('h-4 w-4', active ? 'text-brand' : 'text-copy-muted')}
                aria-hidden="true"
              />
              {option.label}
            </button>
          );
        })}
      </div>
    ) : null;

  const storeButton = (
    <Button
      variant="primary"
      icon={<ArrowRight className="h-4 w-4" />}
      onClick={() => navigate('/addons')}
    >
      Open Add-on Store
    </Button>
  );

  return (
    <div className="relative">
      <div
        className="pointer-events-none absolute inset-x-0 top-0 -z-10 h-[420px] overflow-hidden"
        aria-hidden="true"
      >
        <div className="absolute -top-44 left-1/2 h-[420px] w-[760px] -translate-x-1/2 rounded-full bg-brand/[0.07] blur-[130px]" />
      </div>

      <div className="container-page pb-20 pt-28 sm:pt-32">
        {headerBlock}
        {typeSwitcher}

        {catalogsQuery.isPending ? (
          <CatalogLoading />
        ) : catalogsQuery.isError && !catalogsQuery.data ? (
          <ErrorState
            className="mt-10"
            title="Catalogs couldn't load"
            message={errorMessage(catalogsQuery.error)}
            onRetry={() => void catalogsQuery.refetch()}
          />
        ) : allCatalogs.length === 0 ? (
          <EmptyState
            className="mt-10"
            icon={Puzzle}
            title="No catalogs available yet"
            description="Catalogs come from the add-ons you install. Add a catalog-capable add-on — Cinemeta is the quickest start — and its catalogs will show up here."
            action={storeButton}
          />
        ) : typeCatalogs.length === 0 || !selectedCatalog ? (
          <EmptyState
            className="mt-10"
            icon={Clapperboard}
            title={`No ${TYPE_NOUN[activeType]} catalogs yet`}
            description={`Your installed add-ons don't expose a ${TYPE_NOUN[activeType]} catalog right now. Add or enable one in the Add-on Store, then come back.`}
            action={storeButton}
          />
        ) : (
          <>
            <section className="mt-7" aria-label="Choose a catalog">
              <div className="mb-2.5 flex items-center justify-between gap-3">
                <p className="text-[0.7rem] font-semibold uppercase tracking-[0.18em] text-copy-muted">
                  Catalog
                </p>
                <span className="text-xs text-copy-muted">
                  {typeCatalogs.length} {typeCatalogs.length === 1 ? 'catalog' : 'catalogs'}
                </span>
              </div>
              <div className="scrollbar-none -mx-1 flex gap-2 overflow-x-auto px-1 pb-2">
                {typeCatalogs.map((catalog) => {
                  const active = catalogKey(selectedCatalog) === catalogKey(catalog);
                  return (
                    <button
                      key={catalogKey(catalog)}
                      type="button"
                      aria-pressed={active}
                      onClick={() => handleSelectCatalog(catalog)}
                      className={cn(
                        'group inline-flex shrink-0 items-center gap-2 rounded-full border py-2 pl-3.5 pr-4 text-left transition-all duration-200',
                        active
                          ? 'border-brand/50 bg-brand/[0.12] text-white shadow-[0_0_0_1px_rgba(229,9,20,0.15)]'
                          : 'border-white/[0.08] bg-white/[0.03] text-copy-secondary hover:border-white/20 hover:bg-white/[0.06] hover:text-white',
                      )}
                    >
                      <span
                        className={cn(
                          'h-1.5 w-1.5 shrink-0 rounded-full transition-colors',
                          active ? 'bg-brand' : 'bg-white/20 group-hover:bg-white/40',
                        )}
                        aria-hidden="true"
                      />
                      <span className="whitespace-nowrap text-sm font-medium leading-none">
                        {catalog.name}
                      </span>
                      <span
                        className={cn(
                          'whitespace-nowrap text-[0.68rem] leading-none',
                          active ? 'text-white/60' : 'text-copy-muted',
                        )}
                      >
                        {catalog.addonName}
                      </span>
                    </button>
                  );
                })}
              </div>
            </section>

            <div className="mt-4 rounded-xl border border-white/[0.06] bg-white/[0.02] p-3">
              <div className="flex flex-wrap items-center gap-2.5">
                <span className="hidden items-center gap-1.5 pl-1 pr-1 text-[0.68rem] font-semibold uppercase tracking-[0.16em] text-copy-muted sm:inline-flex">
                  <SlidersHorizontal className="h-3.5 w-3.5" aria-hidden="true" />
                  Filters
                </span>
                <div className="w-full sm:w-auto">
                  <SelectInput
                    aria-label="Filter by genre"
                    value={urlGenre}
                    onChange={(event) => handleGenreChange(event.target.value)}
                    options={genreOptions}
                    className="h-10 w-full sm:w-[11rem]"
                  />
                </div>
                <div className="w-full sm:w-auto">
                  <SelectInput
                    aria-label="Filter by year"
                    value={urlYear}
                    onChange={(event) => handleYearChange(event.target.value)}
                    options={yearOptions}
                    className="h-10 w-full sm:w-[8.75rem]"
                  />
                </div>
                <div className="w-full sm:w-auto">
                  <SelectInput
                    aria-label="Minimum rating"
                    value={urlMinRating}
                    onChange={(event) => handleMinRatingChange(event.target.value)}
                    options={MIN_RATING_OPTIONS}
                    className="h-10 w-full sm:w-[9.5rem]"
                  />
                </div>
                {hasActiveFilters ? (
                  <Button
                    variant="ghost"
                    size="sm"
                    className="sm:ml-auto"
                    icon={<X className="h-3.5 w-3.5" />}
                    onClick={clearFilters}
                  >
                    Clear filters
                  </Button>
                ) : null}
              </div>
            </div>

            <div className="mt-6 flex flex-wrap items-end justify-between gap-x-4 gap-y-1.5">
              <div className="min-w-0">
                <p className="truncate text-sm font-medium text-white">
                  {selectedCatalog.name}
                  <span className="text-copy-muted"> · via {selectedCatalog.addonName}</span>
                </p>
                {activeType === 'anime' && forcedGenre ? (
                  <p className="mt-0.5 text-xs text-copy-muted">
                    Anime view · {forcedGenre} included
                    {isNativeAnime ? ' · dedicated anime catalog' : ''}
                  </p>
                ) : null}
              </div>
              <div className="flex items-center gap-2 text-xs text-copy-muted" aria-live="polite">
                {discoverQuery.isFetching && !discoverQuery.isFetchingNextPage ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin text-brand" aria-hidden="true" />
                ) : null}
                {settling ? (
                  <span>Updating filters…</span>
                ) : (
                  <span>
                    {items.length} {items.length === 1 ? 'title' : 'titles'} loaded
                  </span>
                )}
              </div>
            </div>

            <div className="mt-5">
              {discoverQuery.isPending ? (
                <div aria-busy="true" aria-label="Loading titles">
                  <PosterGridSkeleton count={18} />
                </div>
              ) : discoverQuery.isError && items.length === 0 ? (
                <ErrorState
                  title="This catalog couldn't load"
                  message={errorMessage(discoverQuery.error)}
                  onRetry={() => void discoverQuery.refetch()}
                />
              ) : items.length === 0 ? (
                hasActiveFilters ? (
                  <EmptyState
                    icon={Clapperboard}
                    title="Nothing matches these filters"
                    description={`No titles in ${selectedCatalog.name} match the current filter combination. Try a different genre, year or rating.`}
                    action={
                      <Button
                        variant="secondary"
                        icon={<X className="h-4 w-4" />}
                        onClick={clearFilters}
                      >
                        Clear filters
                      </Button>
                    }
                  />
                ) : (
                  <EmptyState
                    icon={Film}
                    title="This catalog came back empty"
                    description={`${selectedCatalog.name} from ${selectedCatalog.addonName} didn't return any titles. It may be temporarily empty or unreachable.`}
                    action={
                      <Button
                        variant="secondary"
                        icon={<RefreshCw className="h-4 w-4" />}
                        onClick={() => void discoverQuery.refetch()}
                      >
                        Refresh
                      </Button>
                    }
                  />
                )
              ) : (
                <>
                  <MediaGrid items={items} />

                  {discoverQuery.isFetchNextPageError ? (
                    <InlineNotice tone="error" className="mx-auto mt-8 max-w-xl">
                      <div className="flex flex-wrap items-center gap-3">
                        <span className="min-w-0 flex-1">
                          Couldn't load more titles: {errorMessage(discoverQuery.error)}
                        </span>
                        <Button
                          variant="secondary"
                          size="sm"
                          icon={<RefreshCw className="h-3.5 w-3.5" />}
                          onClick={() => void discoverQuery.fetchNextPage()}
                        >
                          Try again
                        </Button>
                      </div>
                    </InlineNotice>
                  ) : null}

                  <div className="mt-10 flex flex-col items-center gap-2.5">
                    {discoverQuery.hasNextPage ? (
                      <Button
                        variant="secondary"
                        size="lg"
                        loading={discoverQuery.isFetchingNextPage}
                        disabled={settling}
                        onClick={() => void discoverQuery.fetchNextPage()}
                      >
                        {discoverQuery.isFetchingNextPage ? 'Loading more…' : 'Load more'}
                      </Button>
                    ) : (
                      <p className="text-xs text-copy-muted">
                        You've reached the end · {items.length}{' '}
                        {items.length === 1 ? 'title' : 'titles'}
                      </p>
                    )}
                  </div>
                </>
              )}
            </div>
          </>
        )}
      </div>
    </div>
  );
}
