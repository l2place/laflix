import { useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import clsx from 'clsx';
import { allCatalogs, fetchCatalog } from '@/lib/addons';
import { useStore } from '@/lib/store';
import { typeLabel } from '@/lib/format';
import type { CatalogDef, InstalledAddon, MetaItem } from '@/lib/types';
import { PosterCard, SkeletonGrid } from '@/components/common';

interface TabSource { key: string; addon: InstalledAddon; catalog: CatalogDef }

export default function DiscoverPage() {
  const { enabledAddons, openDetails, watchlist, toggleWatchlist, settings } = useStore();
  const navigate = useNavigate();
  const sources = useMemo<TabSource[]>(() => allCatalogs(enabledAddons).map(({ addon, catalog }) => ({
    key: `${addon.url}:${catalog.type}:${catalog.id}`,
    addon,
    catalog,
  })), [enabledAddons]);
  const [activeKey, setActiveKey] = useState<string>('');
  const [items, setItems] = useState<MetaItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [hasMore, setHasMore] = useState(false);
  const requestId = useRef(0);

  useEffect(() => {
    if (!sources.length) { setActiveKey(''); return; }
    if (!sources.some((s) => s.key === activeKey)) setActiveKey(sources[0].key);
  }, [sources, activeKey]);

  const active = sources.find((s) => s.key === activeKey);
  const canPaginate = Boolean(active && (active.catalog.extra || []).some((e) => e.name === 'skip'));

  useEffect(() => {
    if (!active) { setItems([]); setHasMore(false); return; }
    const id = ++requestId.current;
    setLoading(true);
    setError(null);
    setItems([]);
    fetchCatalog(active.addon, active.catalog).then((res) => {
      if (id !== requestId.current) return;
      setItems(res.metas);
      setHasMore(Boolean(res.hasMore) && (active.catalog.extra || []).some((e) => e.name === 'skip'));
      setLoading(false);
    }).catch((err) => {
      if (id !== requestId.current) return;
      setError(err instanceof Error ? err.message : 'Failed to load catalog');
      setLoading(false);
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeKey, enabledAddons]);

  const loadMore = async () => {
    if (!active || loadingMore) return;
    const id = requestId.current;
    setLoadingMore(true);
    try {
      const res = await fetchCatalog(active.addon, active.catalog, { skip: items.length });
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

  return (
    <div className="container-page pb-20 pt-[92px]">
      <h1 className="page-title">Discover</h1>
      <p className="page-sub">Every catalog from every add-on you have enabled.</p>

      {sources.length === 0 ? (
        <div className="mt-8 rounded-[12px] border border-dashed border-white/12 px-6 py-14 text-center">
          <p className="text-[1.05rem] font-medium text-white">No catalogs yet</p>
          <p className="mt-1 text-[0.9rem] text-muted">Install a catalog add-on such as Cinemeta to browse here.</p>
          <button type="button" onClick={() => navigate('/addons')} className="btn-primary mt-5">Browse add-ons</button>
        </div>
      ) : (
        <>
          <div className="mt-6 grid grid-cols-[repeat(auto-fit,minmax(150px,1fr))] gap-x-1 border-b border-white/[0.08] pb-0">
            {sources.map((s) => {
              const activeTab = s.key === activeKey;
              return (
                <button
                  key={s.key}
                  type="button"
                  onClick={() => setActiveKey(s.key)}
                  className={clsx(
                    'group relative min-w-0 px-3 pb-3 pt-2.5 text-left transition-colors',
                    activeTab ? 'text-white' : 'text-muted hover:text-white',
                  )}
                >
                  <span className="block truncate font-display text-[1.02rem] leading-tight tracking-[0.005em] sm:text-[1.15rem]">
                    {s.catalog.name || s.catalog.id}
                  </span>
                  <span className="mt-1 block text-[0.62rem] font-semibold uppercase tracking-[0.16em] text-dim">
                    {typeLabel(s.catalog.type)}
                  </span>
                  <span className={clsx('absolute inset-x-2 bottom-0 h-[3px] rounded-t transition-opacity', activeTab ? 'bg-accent opacity-100' : 'opacity-0')} />
                </button>
              );
            })}
          </div>

          {active && (
            <p className="mt-5 text-[0.82rem] text-muted">
              {active.addon.manifest.name} · {active.catalog.name || active.catalog.id} · {typeLabel(active.catalog.type)}
              {items.length > 0 && <span className="ml-2 text-dim">{items.length} titles</span>}
            </p>
          )}

          <div className="mt-4">
            {loading ? (
              <SkeletonGrid count={24} />
            ) : error ? (
              <div className="rounded-[10px] border border-err/25 bg-err/[0.06] px-4 py-5 text-[0.9rem] text-err">
                {active?.addon.manifest.name} could not be reached: {error}
              </div>
            ) : items.length === 0 ? (
              <div className="rounded-[10px] border border-dashed border-white/12 px-4 py-10 text-center text-[0.9rem] text-muted">This catalog returned no titles.</div>
            ) : (
              <>
                <div className="grid grid-cols-3 gap-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-8">
                  {items.map((m, i) => (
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
        </>
      )}
    </div>
  );
}
