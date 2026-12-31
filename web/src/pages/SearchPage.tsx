import { useEffect, useMemo, useRef, useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import clsx from 'clsx';
import { searchCatalogs } from '@/lib/addons';
import { useStore } from '@/lib/store';
import type { MetaItem } from '@/lib/types';
import { PosterCard, SkeletonGrid } from '@/components/common';

const KIND_FILTERS: Array<{ id: string; label: string; match: (t: string) => boolean }> = [
  { id: 'all', label: 'All', match: () => true },
  { id: 'movie', label: 'Movies', match: (t) => t === 'movie' },
  { id: 'series', label: 'Series', match: (t) => t === 'series' },
  { id: 'other', label: 'Other', match: (t) => t !== 'movie' && t !== 'series' },
];

export default function SearchPage() {
  const [params] = useSearchParams();
  const query = (params.get('q') || '').trim();
  const { enabledAddons, openDetails, watchlist, toggleWatchlist, pushRecentSearch, settings } = useStore();
  const [kind, setKind] = useState('all');
  const [results, setResults] = useState<MetaItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [searchedFor, setSearchedFor] = useState('');
  const [error, setError] = useState<string | null>(null);
  const seq = useRef(0);

  useEffect(() => {
    if (!query) {
      seq.current++;
      setResults([]);
      setLoading(false);
      setError(null);
      setSearchedFor('');
      return;
    }
    const id = ++seq.current;
    setLoading(true);
    setError(null);
    const timer = window.setTimeout(() => {
      searchCatalogs(enabledAddons, query).then((metas) => {
        if (id !== seq.current) return;
        setResults(metas);
        setSearchedFor(query);
        setLoading(false);
        if (metas.length > 0) pushRecentSearch(query);
      }).catch((err) => {
        if (id !== seq.current) return;
        setError(err instanceof Error ? err.message : 'Search failed');
        setLoading(false);
      });
    }, 280);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [query, enabledAddons]);

  const filtered = useMemo(() => {
    const f = KIND_FILTERS.find((k) => k.id === kind) || KIND_FILTERS[0];
    return results.filter((m) => f.match(m.type));
  }, [results, kind]);

  const searchableCount = useMemo(
    () => enabledAddons.reduce((n, a) => n + (a.manifest.catalogs || []).filter((c) => (c.extra || []).some((e) => e.name === 'search')).length, 0),
    [enabledAddons],
  );

  return (
    <div className="container-page pb-20 pt-[92px]">
      <h1 className="page-title">Search</h1>
      <p className="page-sub">Type in the top search bar to search across every add-on.</p>

      <div className="mt-5 flex flex-wrap gap-1.5">
        {KIND_FILTERS.map((k) => (
          <button
            key={k.id}
            type="button"
            onClick={() => setKind(k.id)}
            className={clsx(
              'rounded-[5px] px-3 py-1.5 text-[0.82rem] font-semibold transition',
              kind === k.id ? 'bg-white text-[#141414]' : 'bg-white/[0.08] text-copy hover:bg-white/[0.14]',
            )}
          >
            {k.label}
          </button>
        ))}
      </div>

      {!query ? (
        <div className="mt-10 rounded-[12px] border border-dashed border-white/12 px-6 py-12 text-center">
          <p className="text-[1.02rem] font-medium text-white">Search your catalogs</p>
          <p className="mx-auto mt-1 max-w-md text-[0.9rem] text-muted">
            {searchableCount > 0
              ? 'Open the search bar in the top navigation (or press the magnifier) and type a title. Results fan out across every searchable catalog.'
              : 'None of your installed add-ons expose searchable catalogs yet. Install Cinemeta to enable search.'}
          </p>
          {settings.recentSearches.length > 0 && (
            <div className="mt-5 flex flex-wrap items-center justify-center gap-2">
              <span className="label">Recent</span>
              {settings.recentSearches.map((r) => (
                <span key={r} className="rounded-full border border-white/12 px-3 py-1 text-[0.8rem] text-copy">{r}</span>
              ))}
            </div>
          )}
        </div>
      ) : loading ? (
        <div className="mt-6">
          <p className="mb-3 text-[0.85rem] text-muted">Searching for “{query}”…</p>
          <SkeletonGrid count={16} />
        </div>
      ) : error ? (
        <div className="mt-6 rounded-[10px] border border-err/25 bg-err/[0.06] px-4 py-5 text-[0.9rem] text-err">
          Search failed: {error}
        </div>
      ) : filtered.length === 0 ? (
        <div className="mt-8 rounded-[12px] border border-dashed border-white/12 px-6 py-12 text-center">
          <p className="text-[1rem] font-medium text-white">No results for “{query}”</p>
          <p className="mt-1 text-[0.88rem] text-muted">
            {results.length > 0 ? 'Try the All filter — results exist in another content type.' : 'Check the spelling or install more catalog add-ons.'}
          </p>
        </div>
      ) : (
        <>
          <p className="mt-6 text-[0.86rem] text-muted">
            Results for “{searchedFor || query}” <span className="ml-2 text-dim">{filtered.length} titles</span>
          </p>
          <div className="mt-4 grid grid-cols-3 gap-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-8">
            {filtered.map((m, i) => (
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
        </>
      )}
    </div>
  );
}
