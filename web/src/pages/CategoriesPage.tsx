import { useEffect, useMemo, useRef, useState } from 'react';
import { ChevronDown, SlidersHorizontal } from 'lucide-react';
import clsx from 'clsx';
import { allCatalogs, fetchCatalog } from '@/lib/addons';
import { useStore } from '@/lib/store';
import { typeLabel, yearOf } from '@/lib/format';
import type { CatalogDef, InstalledAddon, MetaItem } from '@/lib/types';
import { PosterCard, SkeletonGrid } from '@/components/common';

type SortMode = 'featured' | 'rated' | 'newest' | 'az';

const SORTS: Array<{ id: SortMode; label: string }> = [
  { id: 'featured', label: 'Featured' },
  { id: 'rated', label: 'Top rated' },
  { id: 'newest', label: 'Newest' },
  { id: 'az', label: 'A–Z' },
];

function typePill(t: string): string {
  if (t === 'movie') return 'Movies';
  if (t === 'series') return 'Series';
  return t ? t[0].toUpperCase() + t.slice(1) + 's' : t;
}

export default function CategoriesPage() {
  const { enabledAddons, openDetails, watchlist, toggleWatchlist } = useStore();
  const allSources = useMemo(() => allCatalogs(enabledAddons), [enabledAddons]);
  const [typeFilter, setTypeFilter] = useState<string>('all');
  const [catalogKey, setCatalogKey] = useState<string>('');
  const [genre, setGenre] = useState<string>('');
  const [sort, setSort] = useState<SortMode>('featured');
  const [filtersOpen, setFiltersOpen] = useState(false);
  const [items, setItems] = useState<MetaItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [hasMore, setHasMore] = useState(false);
  const requestId = useRef(0);

  const types = useMemo(() => {
    const list: string[] = [];
    for (const s of allSources) if (!list.includes(s.catalog.type)) list.push(s.catalog.type);
    return list;
  }, [allSources]);

  const visible = useMemo(() => {
    const filtered = typeFilter === 'all' ? allSources : allSources.filter((s) => s.catalog.type === typeFilter);
    return filtered.filter(({ catalog }) => !(catalog.extra || []).some((e) => e.isRequired && !['genre', 'search', 'skip'].includes(e.name)));
  }, [allSources, typeFilter]);

  const keyOf = (s: { addon: InstalledAddon; catalog: CatalogDef }) => `${s.addon.url}:${s.catalog.type}:${s.catalog.id}`;

  // Keep a valid catalog selected whenever the type filter or add-on list changes.
  useEffect(() => {
    if (!visible.length) { setCatalogKey(''); return; }
    if (!visible.some((s) => keyOf(s) === catalogKey)) {
      setCatalogKey(keyOf(visible[0]));
      setGenre('');
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [visible]);

  const active = visible.find((s) => keyOf(s) === catalogKey) || null;

  const genreOptions = useMemo(() => {
    const extra = (active?.catalog.extra || []).find((e) => e.name === 'genre');
    return extra?.options || [];
  }, [active]);

  const canPaginate = Boolean(active && (active.catalog.extra || []).some((e) => e.name === 'skip'));

  // Refetch on catalog/genre change.
  useEffect(() => {
    if (!active) { setItems([]); setHasMore(false); return; }
    const id = ++requestId.current;
    setLoading(true);
    setError(null);
    setItems([]);
    fetchCatalog(active.addon, active.catalog, { genre: genre || undefined }).then((res) => {
      if (id !== requestId.current) return;
      setItems(res.metas);
      setHasMore(Boolean(res.hasMore) && canPaginate);
      setLoading(false);
    }).catch((err) => {
      if (id !== requestId.current) return;
      setError(err instanceof Error ? err.message : 'Failed to load catalog');
      setLoading(false);
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [catalogKey, genre, enabledAddons]);

  const loadMore = async () => {
    if (!active || loadingMore) return;
    const id = requestId.current;
    setLoadingMore(true);
    try {
      const res = await fetchCatalog(active.addon, active.catalog, { genre: genre || undefined, skip: items.length });
      if (id !== requestId.current) return;
      setItems((prev) => {
        const seen = new Set(prev.map((m) => `${m.type}:${m.id}`));
        return [...prev, ...res.metas.filter((m) => !seen.has(`${m.type}:${m.id}`))];
      });
      setHasMore(Boolean(res.hasMore));
    } catch (err) {
      if (id === requestId.current) setError(err instanceof Error ? err.message : 'Failed to load more');
    } finally {
      if (id === requestId.current) setLoadingMore(false);
    }
  };

  const sorted = useMemo(() => {
    const list = [...items];
    if (sort === 'rated') list.sort((a, b) => Number(b.imdbRating || 0) - Number(a.imdbRating || 0));
    else if (sort === 'newest') list.sort((a, b) => Number(yearOf(b) || 0) - Number(yearOf(a) || 0));
    else if (sort === 'az') list.sort((a, b) => (a.name || '').localeCompare(b.name || ''));
    return list;
  }, [items, sort]);

  const activeFilters = (genre ? 1 : 0) + (sort !== 'featured' ? 1 : 0);
  const clear = () => { setGenre(''); setSort('featured'); };

  return (
    <div className="container-page pb-20 pt-[92px]">
      <h1 className="page-title">Categories</h1>
      <p className="page-sub">Every catalog, genre and year from all of your add-ons — browse, filter, sort and keep loading.</p>

      <div className="mt-5 flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap gap-1.5">
          <Pill active={typeFilter === 'all'} onClick={() => setTypeFilter('all')}>All</Pill>
          {types.map((t) => (
            <Pill key={t} active={typeFilter === t} onClick={() => setTypeFilter(t)}>{typePill(t)}</Pill>
          ))}
        </div>
        <button
          type="button"
          onClick={() => setFiltersOpen((v) => !v)}
          className="inline-flex items-center gap-2 rounded-[6px] border border-white/12 bg-[#1d1d1d] px-3.5 py-2 text-[0.86rem] font-medium text-white transition hover:border-white/25"
        >
          <SlidersHorizontal size={15} />
          Filters
          {activeFilters > 0 && (
            <span className="flex h-5 min-w-5 items-center justify-center rounded-full bg-accent px-1 text-[0.68rem] font-bold text-white">{activeFilters}</span>
          )}
          <ChevronDown size={15} className={clsx('text-muted transition-transform', filtersOpen && 'rotate-180')} />
        </button>
      </div>

      {filtersOpen && (
        <div className="mt-4 grid gap-2.5 rounded-[12px] border border-white/[0.08] bg-[#1a1a1a] p-3 sm:grid-cols-3">
          <SelectBox label="Catalog">
            <select
              value={catalogKey}
              onChange={(e) => { setCatalogKey(e.target.value); setGenre(''); }}
              className="w-full appearance-none bg-transparent pr-6 text-[0.92rem] font-medium text-white focus:outline-none"
            >
              {visible.map((s) => (
                <option key={keyOf(s)} value={keyOf(s)} className="bg-[#1c1c1c]">
                  {s.addon.manifest.name} · {s.catalog.name || s.catalog.id} ({typeLabel(s.catalog.type)})
                </option>
              ))}
            </select>
          </SelectBox>
          <SelectBox label="Genre / Year">
            <select
              value={genre}
              onChange={(e) => setGenre(e.target.value)}
              className="w-full appearance-none bg-transparent pr-6 text-[0.92rem] font-medium text-white focus:outline-none"
            >
              <option value="" className="bg-[#1c1c1c]">All</option>
              {genreOptions.map((g) => <option key={g} value={g} className="bg-[#1c1c1c]">{g}</option>)}
            </select>
          </SelectBox>
          <SelectBox label="Sort">
            <select
              value={sort}
              onChange={(e) => setSort(e.target.value as SortMode)}
              className="w-full appearance-none bg-transparent pr-6 text-[0.92rem] font-medium text-white focus:outline-none"
            >
              {SORTS.map((s) => <option key={s.id} value={s.id} className="bg-[#1c1c1c]">{s.label}</option>)}
            </select>
          </SelectBox>
          <div className="self-end" />
        </div>
      )}

      <div className="mt-5 flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-white/[0.07] pt-4 text-[0.84rem]">
        <span className="font-medium text-white">
          {active ? `${active.addon.manifest.name} · ${active.catalog.name || active.catalog.id}` : 'No catalog'}
        </span>
        {active && <span className="text-muted">{typePill(active.catalog.type)}</span>}
        {genre && <span className="text-muted">Genre: {genre}</span>}
        {sort !== 'featured' && <span className="text-muted">Sort: {SORTS.find((s) => s.id === sort)?.label}</span>}
        {!loading && !error && <span className="text-[0.8rem] text-dim">{sorted.length} titles</span>}
        {activeFilters > 0 && (
          <button type="button" onClick={clear} className="ml-auto text-[0.8rem] font-medium text-muted underline-offset-2 hover:text-white hover:underline">Clear</button>
        )}
      </div>

      <div className="mt-4">
        {!active ? (
          <div className="rounded-[12px] border border-dashed border-white/12 px-6 py-14 text-center">
            <p className="text-[1rem] font-medium text-white">Nothing to browse yet</p>
            <p className="mt-1 text-[0.9rem] text-muted">Install a catalog add-on such as Cinemeta to unlock Categories.</p>
          </div>
        ) : loading ? (
          <SkeletonGrid count={24} />
        ) : error ? (
          <div className="rounded-[10px] border border-err/25 bg-err/[0.06] px-4 py-5 text-[0.9rem] text-err">
            {active.addon.manifest.name} could not be reached: {error}
          </div>
        ) : sorted.length === 0 ? (
          <div className="rounded-[10px] border border-dashed border-white/12 px-4 py-10 text-center text-[0.9rem] text-muted">No titles in this selection.</div>
        ) : (
          <>
            <div className="grid grid-cols-3 gap-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-8">
              {sorted.map((m, i) => (
                <PosterCard
                  key={`${m.type}:${m.id}:${i}`}
                  meta={m}
                  onOpen={openDetails}
                  className="!w-full"
                  inList={Boolean(watchlist[`${m.type}:${m.id}`])}
                  onToggleList={toggleWatchlist}
                />
              ))}
            </div>
            <div className="mt-8 flex justify-center">
              {hasMore && canPaginate ? (
                <button type="button" onClick={loadMore} disabled={loadingMore} className="btn-ghost min-w-[160px]">
                  {loadingMore ? 'Loading…' : 'Load more'}
                </button>
              ) : (
                <span className="text-[0.82rem] text-dim">End of catalog</span>
              )}
            </div>
          </>
        )}
      </div>
    </div>
  );
}

function Pill({ children, active, onClick }: { children: React.ReactNode; active: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={clsx(
        'rounded-[5px] px-3 py-1.5 text-[0.82rem] font-semibold transition',
        active ? 'bg-white text-[#141414]' : 'bg-white/[0.08] text-copy hover:bg-white/[0.14]',
      )}
    >
      {children}
    </button>
  );
}

function SelectBox({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="relative block rounded-[8px] border border-white/10 bg-[#212121] px-3 pb-2 pt-2 focus-within:border-white/30">
      <span className="label block text-[0.62rem]">{label}</span>
      <span className="mt-1 block">{children}</span>
      <ChevronDown size={16} className="pointer-events-none absolute bottom-2.5 right-2.5 text-muted" />
    </label>
  );
}
