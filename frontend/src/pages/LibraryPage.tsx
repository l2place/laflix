import { useState } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { useMutation, useQuery } from '@tanstack/react-query';
import {
  Bookmark,
  CheckCircle2,
  Compass,
  FolderHeart,
  Heart,
  History,
  PlayCircle,
  SearchX,
  Trash2,
  type LucideIcon,
} from 'lucide-react';
import { api, errorMessage } from '@/lib/api';
import { pluralize } from '@/lib/utils';
import type { MediaSummary, WatchHistoryEntry } from '@/types/api';
import { toast } from '@/stores/uiStore';
import { Tabs, type TabItem } from '@/components/ui/Tabs';
import { Button } from '@/components/ui/Button';
import { Modal } from '@/components/ui/Modal';
import { EmptyState, ErrorState, PosterGridSkeleton } from '@/components/ui/States';
import { useLibraryInvalidation } from '@/components/library/useLibraryInvalidation';
import { LibraryPosterGrid } from '@/components/library/LibraryPosterGrid';
import { HistoryList, HistoryListSkeleton } from '@/components/library/HistoryList';
import { CollectionsSection } from '@/components/library/CollectionsSection';
import { LibraryToolbar, type SortOption } from '@/components/library/LibraryToolbar';

const TAB_VALUES = ['watchlist', 'favorites', 'watching', 'completed', 'recentlyWatched', 'collections'] as const;
type LibraryTab = (typeof TAB_VALUES)[number];
type GridTab = 'watchlist' | 'favorites' | 'watching' | 'completed';

function isLibraryTab(value: string | null): value is LibraryTab {
  return value !== null && (TAB_VALUES as readonly string[]).includes(value);
}

const TAB_DEFS: { value: LibraryTab; label: string; icon: LucideIcon }[] = [
  { value: 'watchlist', label: 'Watchlist', icon: Bookmark },
  { value: 'favorites', label: 'Favorites', icon: Heart },
  { value: 'watching', label: 'Watching', icon: PlayCircle },
  { value: 'completed', label: 'Completed', icon: CheckCircle2 },
  { value: 'recentlyWatched', label: 'Recently Watched', icon: History },
  { value: 'collections', label: 'Collections', icon: FolderHeart },
];

const GRID_SORT_OPTIONS: SortOption[] = [
  { value: 'default', label: 'Default' },
  { value: 'title', label: 'Title A–Z' },
  { value: 'year', label: 'Year (newest)' },
  { value: 'rating', label: 'Rating (highest)' },
];

const HISTORY_SORT_OPTIONS: SortOption[] = [
  { value: 'default', label: 'Newest first' },
  { value: 'title', label: 'Title A–Z' },
  { value: 'longest', label: 'Longest watched' },
];

const GRID_EMPTY: Record<GridTab, { icon: LucideIcon; title: string; description: string }> = {
  watchlist: {
    icon: Bookmark,
    title: 'Your watchlist is empty',
    description: 'Save movies and series to watch later — everything here stays on this device.',
  },
  favorites: {
    icon: Heart,
    title: 'No favorites yet',
    description: 'Mark the titles you love and they will collect here for quick access.',
  },
  watching: {
    icon: PlayCircle,
    title: 'Nothing in progress',
    description: 'Start watching a title and your resume point will show up here.',
  },
  completed: {
    icon: CheckCircle2,
    title: 'No completed titles yet',
    description: 'Titles you finish will collect here so you always know what you have seen.',
  },
};

const GRID_REMOVE_LABEL: Record<GridTab, (media: MediaSummary) => string> = {
  watchlist: (media) => `Remove ${media.name} from watchlist`,
  favorites: (media) => `Remove ${media.name} from favorites`,
  watching: (media) => `Remove ${media.name} from Continue Watching`,
  completed: (media) => `Clear ${media.name} from completed`,
};

const GRID_SEARCH_PLACEHOLDER: Record<GridTab, string> = {
  watchlist: 'Search watchlist',
  favorites: 'Search favorites',
  watching: 'Search watching',
  completed: 'Search completed',
};

const CTA_LINK =
  'inline-flex h-10 items-center justify-center gap-2 rounded-md bg-brand px-4 text-sm font-semibold text-white shadow-[0_10px_30px_-12px_rgba(229,9,20,0.8)] transition-colors hover:bg-brand-hover';

const STAT_KEYS = ['watchlist', 'favorites', 'watching', 'collections'] as const;

function yearNumber(media: MediaSummary): number {
  const raw = media.year ?? media.releaseInfo ?? '';
  const parsed = Number.parseInt(raw, 10);
  return Number.isFinite(parsed) ? parsed : 0;
}

function filterAndSortMedia(items: MediaSummary[], query: string, sort: string): MediaSummary[] {
  const needle = query.trim().toLowerCase();
  const filtered = needle ? items.filter((item) => item.name.toLowerCase().includes(needle)) : items;
  if (sort === 'default') return filtered;
  const next = [...filtered];
  if (sort === 'title') {
    next.sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }));
  } else if (sort === 'year') {
    next.sort((a, b) => yearNumber(b) - yearNumber(a));
  } else if (sort === 'rating') {
    next.sort((a, b) => (b.imdbRating ?? -1) - (a.imdbRating ?? -1));
  }
  return next;
}

function filterAndSortHistory(entries: WatchHistoryEntry[], query: string, sort: string): WatchHistoryEntry[] {
  const needle = query.trim().toLowerCase();
  const filtered = needle ? entries.filter((entry) => entry.title.toLowerCase().includes(needle)) : entries;
  if (sort === 'title') {
    return [...filtered].sort((a, b) => a.title.localeCompare(b.title, undefined, { sensitivity: 'base' }));
  }
  if (sort === 'longest') {
    return [...filtered].sort((a, b) => (b.durationSeconds ?? 0) - (a.durationSeconds ?? 0));
  }
  return filtered;
}

export default function LibraryPage() {
  const [searchParams, setSearchParams] = useSearchParams();
  const tabParam = searchParams.get('tab');
  const tab: LibraryTab = isLibraryTab(tabParam) ? tabParam : 'watchlist';
  const collectionId = searchParams.get('collection');

  const [query, setQuery] = useState('');
  const [sort, setSort] = useState('default');
  const [clearOpen, setClearOpen] = useState(false);

  const invalidate = useLibraryInvalidation();

  const watchlistQuery = useQuery({
    queryKey: ['library', 'watchlist'],
    queryFn: () => api.library.list({ tab: 'watchlist' }),
    staleTime: 30_000,
  });
  const favoritesQuery = useQuery({
    queryKey: ['library', 'favorites'],
    queryFn: () => api.library.list({ tab: 'favorites' }),
    staleTime: 30_000,
  });
  const watchingQuery = useQuery({
    queryKey: ['library', 'watching'],
    queryFn: () => api.library.list({ tab: 'watching' }),
    staleTime: 30_000,
  });
  const completedQuery = useQuery({
    queryKey: ['library', 'completed'],
    queryFn: () => api.library.list({ tab: 'completed' }),
    staleTime: 30_000,
  });
  const historyQuery = useQuery({
    queryKey: ['history'],
    queryFn: () => api.library.history(100),
    staleTime: 30_000,
  });
  const collectionsQuery = useQuery({
    queryKey: ['collections'],
    queryFn: api.library.collections.list,
    staleTime: 30_000,
  });

  const removeMutation = useMutation({
    mutationFn: async ({ targetTab, media }: { targetTab: GridTab; media: MediaSummary }) => {
      if (targetTab === 'watchlist') return api.library.removeWatchlist(media.type, media.id);
      if (targetTab === 'favorites') return api.library.removeFavorite(media.type, media.id);
      return api.library.deleteProgress(media.type, media.id);
    },
    onSuccess: (_result, { targetTab, media }) => {
      invalidate(targetTab === 'watching' || targetTab === 'completed' ? ['progress'] : []);
      const message: Record<GridTab, string> = {
        watchlist: `Removed "${media.name}" from watchlist`,
        favorites: `Removed "${media.name}" from favorites`,
        watching: `Removed "${media.name}" from Continue Watching`,
        completed: `Cleared "${media.name}" from completed`,
      };
      toast(message[targetTab], 'success');
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const removeHistory = useMutation({
    mutationFn: (entry: WatchHistoryEntry) => api.library.removeHistory(entry.id),
    onSuccess: (_result, entry) => {
      invalidate(['history']);
      toast(`Removed "${entry.title}" from history`, 'success');
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const clearHistory = useMutation({
    mutationFn: () => api.library.clearHistory(),
    onSuccess: (result) => {
      invalidate(['history']);
      toast(`Cleared ${pluralize(result.cleared, 'history entry', 'history entries')}`, 'success');
      setClearOpen(false);
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const handleTabChange = (next: LibraryTab) => {
    const params = new URLSearchParams(searchParams);
    params.set('tab', next);
    params.delete('collection');
    setSearchParams(params);
    setQuery('');
    setSort('default');
    setClearOpen(false);
  };

  const counts: Partial<Record<LibraryTab, number>> = {
    watchlist: watchlistQuery.data?.total,
    favorites: favoritesQuery.data?.total,
    watching: watchingQuery.data?.total,
    completed: completedQuery.data?.total,
    recentlyWatched: historyQuery.data?.length,
    collections: collectionsQuery.data?.length,
  };

  const tabItems: TabItem<LibraryTab>[] = TAB_DEFS.map((def) => {
    const Icon = def.icon;
    const count = counts[def.value];
    return {
      value: def.value,
      label: def.label,
      icon: <Icon className="h-[15px] w-[15px]" aria-hidden />,
      ...(count !== undefined ? { count } : {}),
    };
  });

  const statValues: Record<(typeof STAT_KEYS)[number], number | undefined> = {
    watchlist: watchlistQuery.data?.total,
    favorites: favoritesQuery.data?.total,
    watching: watchingQuery.data?.total,
    collections: collectionsQuery.data?.length,
  };
  const statLabels: Record<(typeof STAT_KEYS)[number], string> = {
    watchlist: 'Watchlist',
    favorites: 'Favorites',
    watching: 'In progress',
    collections: 'Collections',
  };

  const activeGridTab: GridTab | null =
    tab === 'watchlist' || tab === 'favorites' || tab === 'watching' || tab === 'completed' ? tab : null;
  const activeGridQuery =
    activeGridTab === 'watchlist'
      ? watchlistQuery
      : activeGridTab === 'favorites'
        ? favoritesQuery
        : activeGridTab === 'watching'
          ? watchingQuery
          : activeGridTab === 'completed'
            ? completedQuery
            : null;

  const gridItems = activeGridQuery?.data?.items ?? [];
  const visibleItems = activeGridTab ? filterAndSortMedia(gridItems, query, sort) : [];
  const gridCountLabel = activeGridQuery?.data
    ? query.trim()
      ? `${visibleItems.length} of ${gridItems.length} ${gridItems.length === 1 ? 'title' : 'titles'}`
      : pluralize(gridItems.length, 'title')
    : '—';

  const historyEntries = historyQuery.data ?? [];
  const visibleHistory = filterAndSortHistory(historyEntries, query, sort);
  const historyCountLabel = historyQuery.data
    ? query.trim()
      ? `${visibleHistory.length} of ${historyEntries.length} ${historyEntries.length === 1 ? 'entry' : 'entries'}`
      : pluralize(historyEntries.length, 'entry', 'entries')
    : '—';

  const pendingHistoryId = removeHistory.isPending ? (removeHistory.variables?.id ?? null) : null;

  return (
    <div className="container-page pb-24 pt-28 sm:pt-32">
      <header className="flex flex-col gap-6 lg:flex-row lg:items-end lg:justify-between">
        <div className="min-w-0">
          <p className="eyebrow">Your library</p>
          <h1 className="mt-2 font-display text-[2.4rem] font-extrabold leading-[1] tracking-[-0.03em] text-white sm:text-5xl">
            Library
          </h1>
          <p className="mt-3 max-w-xl text-sm leading-relaxed text-copy-secondary sm:text-[0.95rem]">
            Everything you save, start or finish lives in the local LAFLIX database on this device — no
            account, no cloud sync.
          </p>
        </div>
        <dl className="grid grid-cols-2 gap-2 sm:grid-cols-4 lg:gap-3">
          {STAT_KEYS.map((key) => (
            <div
              key={key}
              className="min-w-[112px] rounded-xl border border-white/[0.06] bg-ink-card/70 px-4 py-3"
            >
              <dt className="text-[0.64rem] font-semibold uppercase tracking-[0.14em] text-copy-muted">
                {statLabels[key]}
              </dt>
              <dd className="mt-1 font-display text-2xl font-extrabold leading-none tabular-nums text-white">
                {statValues[key] ?? '—'}
              </dd>
            </div>
          ))}
        </dl>
      </header>

      <div className="mt-8">
        <Tabs items={tabItems} value={tab} onChange={handleTabChange} variant="underline" />
      </div>

      {activeGridTab && activeGridQuery ? (
        <div className="mt-5">
          <LibraryToolbar
            query={query}
            onQueryChange={setQuery}
            placeholder={GRID_SEARCH_PLACEHOLDER[activeGridTab]}
            sort={sort}
            onSortChange={setSort}
            sortOptions={GRID_SORT_OPTIONS}
            countLabel={gridCountLabel}
          />

          <div className="mt-6">
            {activeGridQuery.isLoading ? (
              <PosterGridSkeleton count={12} />
            ) : activeGridQuery.isError ? (
              <ErrorState
                title="Couldn't load this shelf"
                message={errorMessage(activeGridQuery.error)}
                onRetry={() => void activeGridQuery.refetch()}
              />
            ) : gridItems.length === 0 ? (
              <EmptyState
                icon={GRID_EMPTY[activeGridTab].icon}
                title={GRID_EMPTY[activeGridTab].title}
                description={GRID_EMPTY[activeGridTab].description}
                action={
                  <Link to="/discover" className={CTA_LINK}>
                    <Compass className="h-4 w-4" aria-hidden />
                    Browse Discover
                  </Link>
                }
              />
            ) : visibleItems.length === 0 ? (
              <EmptyState
                icon={SearchX}
                title="No titles match"
                description={`Nothing in this tab matches "${query.trim()}".`}
                action={
                  <Button variant="secondary" onClick={() => setQuery('')}>
                    Clear search
                  </Button>
                }
              />
            ) : (
              <LibraryPosterGrid
                items={visibleItems}
                onRemove={(media) => removeMutation.mutate({ targetTab: activeGridTab, media })}
                removeLabel={GRID_REMOVE_LABEL[activeGridTab]}
              />
            )}
          </div>
        </div>
      ) : null}

      {tab === 'recentlyWatched' ? (
        <div className="mt-5">
          <LibraryToolbar
            query={query}
            onQueryChange={setQuery}
            placeholder="Search watch history"
            sort={sort}
            onSortChange={setSort}
            sortOptions={HISTORY_SORT_OPTIONS}
            countLabel={historyCountLabel}
          >
            <Button
              variant="outline"
              size="sm"
              icon={<Trash2 className="h-3.5 w-3.5" aria-hidden />}
              disabled={historyEntries.length === 0 || historyQuery.isLoading}
              onClick={() => setClearOpen(true)}
            >
              Clear history
            </Button>
          </LibraryToolbar>

          <div className="mt-6">
            {historyQuery.isLoading ? (
              <HistoryListSkeleton />
            ) : historyQuery.isError ? (
              <ErrorState
                title="Couldn't load watch history"
                message={errorMessage(historyQuery.error)}
                onRetry={() => void historyQuery.refetch()}
              />
            ) : historyEntries.length === 0 ? (
              <EmptyState
                icon={History}
                title="No watch history yet"
                description="Everything you play shows up here so you can jump back in where you left off."
                action={
                  <Link to="/discover" className={CTA_LINK}>
                    <Compass className="h-4 w-4" aria-hidden />
                    Browse Discover
                  </Link>
                }
              />
            ) : visibleHistory.length === 0 ? (
              <EmptyState
                icon={SearchX}
                title="No history matches"
                description={`Nothing in your watch history matches "${query.trim()}".`}
                action={
                  <Button variant="secondary" onClick={() => setQuery('')}>
                    Clear search
                  </Button>
                }
              />
            ) : (
              <HistoryList
                entries={visibleHistory}
                onRemove={(entry) => removeHistory.mutate(entry)}
                pendingId={pendingHistoryId}
              />
            )}
          </div>
        </div>
      ) : null}

      {tab === 'collections' ? (
        <div className="mt-6">
          <CollectionsSection collectionId={collectionId} />
        </div>
      ) : null}

      <Modal
        open={clearOpen}
        onClose={() => {
          if (!clearHistory.isPending) setClearOpen(false);
        }}
        title="Clear watch history?"
        description="This removes every entry from your watch history on this device. Your watchlist, favorites, collections and resume progress are kept."
        size="sm"
        footer={
          <>
            <Button variant="ghost" onClick={() => setClearOpen(false)} disabled={clearHistory.isPending}>
              Cancel
            </Button>
            <Button variant="danger" loading={clearHistory.isPending} onClick={() => clearHistory.mutate()}>
              Clear history
            </Button>
          </>
        }
      >
        <p className="text-sm text-copy-secondary">This can&apos;t be undone.</p>
      </Modal>
    </div>
  );
}
