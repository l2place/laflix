import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { ChevronLeft, ChevronRight, Info, Play, X } from 'lucide-react';
import clsx from 'clsx';
import { allCatalogs, fetchCatalog } from '@/lib/addons';
import { useStore } from '@/lib/store';
import { fmtTime, yearOf } from '@/lib/format';
import type { CatalogDef, InstalledAddon, MetaItem, ProgressEntry } from '@/lib/types';
import { PosterCard, SkeletonRow, Spinner } from '@/components/common';
import { Onboarding } from './Onboarding';

interface RowState {
  key: string;
  title: string;
  addonName: string;
  items: MetaItem[];
  loading: boolean;
  error?: string;
  hasMore?: boolean;
}

interface HeroItem { meta: MetaItem; addonName: string }

const ROW_LIMIT_PER_ADDON = 4;
const ROW_LIMIT_TOTAL = 12;

export default function HomePage() {
  const { enabledAddons, settings, progress, watchlist, toggleWatchlist, openDetails, removeProgress } = useStore();
  const navigate = useNavigate();
  const [rows, setRows] = useState<RowState[]>([]);
  const [heroes, setHeroes] = useState<HeroItem[]>([]);
  const [heroLoading, setHeroLoading] = useState(false);
  const [heroIndex, setHeroIndex] = useState(0);
  const [heroPaused, setHeroPaused] = useState(false);

  const showOnboarding = enabledAddons.length === 0 && !settings.onboardingDone;
  const addonKey = enabledAddons.map((a) => `${a.url}:${a.enabled ? 1 : 0}`).join('|');

  const sources = useMemo(() => {
    const all = allCatalogs(enabledAddons);
    const perAddon = new Map<string, number>();
    const picked: Array<{ addon: InstalledAddon; catalog: CatalogDef }> = [];
    for (const s of all) {
      if (picked.length >= ROW_LIMIT_TOTAL) break;
      if ((s.catalog.extra || []).some((e) => e.isRequired)) continue;
      const count = perAddon.get(s.addon.manifest.id) || 0;
      if (count >= ROW_LIMIT_PER_ADDON) continue;
      perAddon.set(s.addon.manifest.id, count + 1);
      picked.push(s);
    }
    return picked;
  }, [enabledAddons]);

  useEffect(() => {
    if (showOnboarding) return;
    let cancelled = false;
    setRows(sources.map(({ addon, catalog }) => ({
      key: `${addon.url}:${catalog.type}:${catalog.id}`,
      title: catalog.name || catalog.id,
      addonName: addon.manifest.name,
      items: [],
      loading: true,
    })));
    setHeroLoading(true);
    for (const { addon, catalog } of sources) {
      const key = `${addon.url}:${catalog.type}:${catalog.id}`;
      fetchCatalog(addon, catalog).then((res) => {
        if (cancelled) return;
        setRows((prev) => prev.map((r) => (r.key === key ? { ...r, items: res.metas, hasMore: res.hasMore, loading: false } : r)));
      }).catch((err) => {
        if (cancelled) return;
        setRows((prev) => prev.map((r) => (r.key === key ? { ...r, loading: false, error: err instanceof Error ? err.message : 'Failed to load' } : r)));
      });
    }
    // Hero: gather the best backdrop-bearing items from the first rows.
    (async () => {
      const picks: HeroItem[] = [];
      const seen = new Set<string>();
      const first = sources.slice(0, 4);
      const results = await Promise.allSettled(first.map(({ addon, catalog }) => fetchCatalog(addon, catalog)));
      if (cancelled) return;
      for (let i = 0; i < results.length; i++) {
        const r = results[i];
        if (r.status !== 'fulfilled') continue;
        const addonName = first[i].addon.manifest.name;
        for (const meta of r.value.metas) {
          if (picks.length >= 5) break;
          const k = `${meta.type}:${meta.id}`;
          if (seen.has(k) || !meta.background) continue;
          seen.add(k);
          picks.push({ meta, addonName });
        }
      }
      setHeroes(picks);
      setHeroIndex(0);
      setHeroLoading(false);
    })();
    return () => { cancelled = true; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [addonKey, showOnboarding]);

  useEffect(() => {
    if (heroes.length < 2 || heroPaused) return;
    const t = window.setInterval(() => setHeroIndex((i) => (i + 1) % heroes.length), 8000);
    return () => window.clearInterval(t);
  }, [heroes.length, heroPaused]);

  const continueWatching = useMemo(() => {
    const entries = Object.values(progress)
      .filter((p) => p.position > 8 && (!p.duration || p.position < p.duration - 12))
      .sort((a, b) => b.updatedAt - a.updatedAt);
    const seen = new Set<string>();
    const out: ProgressEntry[] = [];
    for (const p of entries) {
      const k = `${p.meta.type}:${p.meta.id}`;
      if (seen.has(k)) continue;
      seen.add(k);
      out.push(p);
    }
    return out.slice(0, 14);
  }, [progress]);

  if (showOnboarding) return <Onboarding />;

  const hero = heroes[heroIndex];

  return (
    <div className="pb-20">
      {/* Billboard */}
      <section
        className="relative min-h-[74vh] w-full overflow-hidden sm:min-h-[86vh]"
        onMouseEnter={() => setHeroPaused(true)}
        onMouseLeave={() => setHeroPaused(false)}
      >
        {hero ? (
          <>
            {heroes.map((h, i) => (
              <img
                key={`${h.meta.type}:${h.meta.id}`}
                src={h.meta.background || h.meta.poster}
                alt=""
                referrerPolicy="no-referrer"
                className={clsx(
                  'absolute inset-0 h-full w-full object-cover object-center transition-opacity duration-[1200ms]',
                  i === heroIndex ? 'opacity-100' : 'opacity-0',
                )}
              />
            ))}
            <div className="absolute inset-0 bg-gradient-to-r from-ink via-ink/70 to-transparent" />
            <div className="absolute inset-x-0 bottom-0 h-[42%] bg-gradient-to-t from-ink via-ink/70 to-transparent" />
            <div className="absolute inset-x-0 top-0 h-32 bg-gradient-to-b from-black/70 to-transparent" />
            <div className="container-page relative flex min-h-[74vh] flex-col justify-end pb-10 pt-32 sm:min-h-[86vh] sm:pb-16">
              <div key={`${hero.meta.id}-${heroIndex}`} className="max-w-[720px] animate-fadeIn">
                <h1 className="font-display text-[2.5rem] leading-[1.04] text-white text-shadow-hero sm:text-[3.4rem] lg:text-[4rem]">
                  {hero.meta.name}
                </h1>
                <p className="mt-3 flex flex-wrap items-center gap-x-2 text-[0.86rem] text-copy/90 text-shadow-hero">
                  {hero.meta.releaseInfo && <span>{hero.meta.releaseInfo}</span>}
                  {hero.meta.imdbRating && <><span>·</span><span>IMDb {hero.meta.imdbRating}</span></>}
                  {hero.meta.genres?.slice(0, 3).map((g) => <span key={g}><span className="mr-2">·</span>{g}</span>)}
                </p>
                {hero.meta.description && (
                  <p className="mt-3 line-clamp-3 max-w-[560px] text-[0.94rem] leading-relaxed text-copy text-shadow-hero">
                    {hero.meta.description}
                  </p>
                )}
                <div className="mt-5 flex items-center gap-3">
                  <button type="button" onClick={() => { openDetails(hero.meta); }} className="inline-flex items-center gap-2 whitespace-nowrap rounded-[6px] bg-white px-6 py-2.5 text-[0.95rem] font-semibold text-[#141414] transition hover:bg-white/85">
                    <Play size={17} fill="currentColor" /> Play
                  </button>
                  <button type="button" onClick={() => { openDetails(hero.meta); }} className="inline-flex items-center gap-2 whitespace-nowrap rounded-[6px] bg-white/[0.22] px-5 py-2.5 text-[0.95rem] font-medium text-white backdrop-blur transition hover:bg-white/[0.32]">
                    <Info size={17} /> More Info
                  </button>
                </div>
              </div>
              {heroes.length > 1 && (
                <div className="mt-8 flex justify-end">
                  <div className="flex items-center gap-1.5">
                    {heroes.map((h, i) => (
                      <button
                        key={`${h.meta.id}-${i}`}
                        type="button"
                        aria-label={`Featured ${i + 1}`}
                        onClick={() => setHeroIndex(i)}
                        className={clsx('h-[4px] rounded-full transition-all duration-300', i === heroIndex ? 'w-5 bg-accent' : 'w-[5px] bg-white/40 hover:bg-white/70')}
                      />
                    ))}
                  </div>
                </div>
              )}
            </div>
          </>
        ) : (
          <div className="container-page relative flex min-h-[74vh] flex-col justify-end pb-14 pt-32 sm:min-h-[86vh]">
            {heroLoading ? (
              <div className="max-w-[620px] space-y-4">
                <div className="skeleton h-16 w-3/4 rounded-lg" />
                <div className="skeleton h-4 w-1/2 rounded" />
                <div className="skeleton h-4 w-full rounded" />
                <div className="skeleton h-4 w-5/6 rounded" />
                <div className="skeleton h-11 w-56 rounded-md" />
              </div>
            ) : (
              <div className="max-w-[560px]">
                <h1 className="font-display text-[2.4rem] leading-tight text-white sm:text-[3.4rem]">Your shelves are empty.</h1>
                <p className="mt-3 text-[0.96rem] text-muted">Install an add-on with catalogs — Cinemeta is the standard choice — and the billboard fills in.</p>
                <button type="button" onClick={() => navigate('/addons')} className="btn-primary mt-5">Browse add-ons</button>
              </div>
            )}
          </div>
        )}
      </section>

      <div className="relative -mt-6 space-y-7">
        {continueWatching.length > 0 && (
          <section>
            <h2 className="container-page mb-2.5 text-[1.15rem] font-semibold text-white sm:text-[1.25rem]">Continue Watching</h2>
            <div className="container-page">
              <div className="scrollbar-none flex gap-3 overflow-x-auto pb-2">
                {continueWatching.map((p) => (
                  <ContinueCard key={p.key} entry={p} onOpen={() => openDetails(p.meta)} onRemove={() => removeProgress(p.key)} />
                ))}
              </div>
            </div>
          </section>
        )}

        {rows.length === 0 && !heroLoading && enabledAddons.length > 0 && (
          <div className="container-page rounded-[12px] border border-dashed border-white/12 px-6 py-12 text-center">
            <p className="text-[1rem] font-medium text-white">No catalogs to show yet</p>
            <p className="mt-1 text-[0.88rem] text-muted">The add-ons you have enabled do not expose catalogs. Install Cinemeta or another catalog add-on.</p>
            <button type="button" onClick={() => navigate('/addons')} className="btn-ghost mt-4">Add catalogs</button>
          </div>
        )}

        {rows.map((row) => (
          <CatalogRow key={row.key} row={row} onOpen={openDetails} watchlist={watchlist} toggleWatchlist={toggleWatchlist} posterSize={settings.posterSize} />
        ))}
      </div>
    </div>
  );
}

function ContinueCard({ entry, onOpen, onRemove }: { entry: ProgressEntry; onOpen: () => void; onRemove: () => void }) {
  const ratio = entry.duration > 0 ? Math.min(1, entry.position / entry.duration) : 0;
  const label = entry.episode
    ? `S${entry.episode.season} E${entry.episode.episode}${entry.episode.title ? ` · ${entry.episode.title}` : ''}`
    : yearOf(entry.meta);
  return (
    <div className="group relative w-[250px] shrink-0 sm:w-[300px]">
      <button type="button" onClick={onOpen} className="block w-full overflow-hidden rounded-[8px] border border-white/[0.08] bg-[#1a1a1a] text-left shadow-[0_8px_26px_rgba(0,0,0,0.4)] transition hover:-translate-y-0.5 hover:border-white/25">
        <span className="relative block aspect-video w-full bg-[#202020]">
          {(entry.meta.background || entry.meta.poster) ? (
            <img src={entry.meta.background || entry.meta.poster} alt="" loading="lazy" referrerPolicy="no-referrer" className="h-full w-full object-cover" />
          ) : (
            <span className="flex h-full w-full items-center justify-center font-display text-4xl text-white/20">{entry.meta.name.slice(0, 1)}</span>
          )}
          <span className="absolute inset-0 bg-gradient-to-t from-black/85 via-black/15 to-transparent" />
          <span className="absolute inset-x-0 bottom-0 p-3">
            <span className="block truncate text-[0.94rem] font-semibold text-white">{entry.meta.name}</span>
            <span className="mt-0.5 block truncate text-[0.74rem] text-muted">{label}</span>
          </span>
          <span className="absolute bottom-0 left-0 right-0 h-[4px] bg-white/20">
            <span className="block h-full bg-accent" style={{ width: `${Math.max(2, ratio * 100)}%` }} />
          </span>
        </span>
      </button>
      <div className="absolute right-2 top-2 flex items-center gap-1.5 opacity-0 transition group-hover:opacity-100">
        <span className="rounded bg-black/70 px-1.5 py-0.5 text-[0.68rem] text-white/80">{fmtTime(entry.position)}</span>
        <button
          type="button"
          aria-label="Remove from Continue Watching"
          onClick={(e) => { e.stopPropagation(); onRemove(); }}
          className="flex h-6 w-6 items-center justify-center rounded-full bg-black/70 text-white hover:bg-black"
        >
          <X size={13} />
        </button>
      </div>
    </div>
  );
}

function CatalogRow({
  row,
  onOpen,
  watchlist,
  toggleWatchlist,
  posterSize,
}: {
  row: RowState;
  onOpen: (meta: MetaItem) => void;
  watchlist: Record<string, { meta: MetaItem }>;
  toggleWatchlist: (meta: MetaItem) => void;
  posterSize: 'sm' | 'md' | 'lg';
}) {
  const scroller = useRef<HTMLDivElement>(null);
  const scrollBy = (dir: number) => {
    const el = scroller.current;
    if (!el) return;
    el.scrollBy({ left: dir * Math.max(320, el.clientWidth * 0.82), behavior: 'smooth' });
  };
  return (
    <section className="group/row">
      <div className="container-page mb-2 flex items-baseline gap-2.5">
        <h2 className="text-[1.15rem] font-semibold text-white sm:text-[1.2rem]">{row.title}</h2>
        <span className="hidden text-[0.74rem] uppercase tracking-[0.14em] text-dim sm:inline">{row.addonName}</span>
      </div>
      {row.loading ? (
        <div className="container-page"><SkeletonRow size={posterSize} /></div>
      ) : row.error ? (
        <div className="container-page">
          <div className="rounded-[8px] border border-white/10 bg-[#1b1b1b] px-4 py-4 text-[0.86rem] text-muted">
            This catalog failed to load from {row.addonName}: {row.error}
          </div>
        </div>
      ) : row.items.length === 0 ? (
        <div className="container-page"><p className="py-3 text-[0.86rem] text-dim">No titles returned by {row.addonName}.</p></div>
      ) : (
        <div className="relative">
          <div ref={scroller} className="scrollbar-none flex gap-3 overflow-x-auto scroll-smooth px-4 pb-2 sm:px-6 lg:px-10">
            {row.items.map((m, i) => (
              <PosterCard
                key={`${m.type}:${m.id}:${i}`}
                meta={m}
                onOpen={onOpen}
                size={posterSize}
                inList={Boolean(watchlist[`${m.type}:${m.id}`])}
                onToggleList={toggleWatchlist}
              />
            ))}
            <span className="w-1 shrink-0" />
          </div>
          <RowArrow side="left" onClick={() => scrollBy(-1)} />
          <RowArrow side="right" onClick={() => scrollBy(1)} />
        </div>
      )}
    </section>
  );
}

function RowArrow({ side, onClick }: { side: 'left' | 'right'; onClick: () => void }) {
  return (
    <button
      type="button"
      aria-label={side === 'left' ? 'Scroll left' : 'Scroll right'}
      onClick={onClick}
      className={clsx(
        'absolute top-1/2 z-10 hidden h-[54px] w-[38px] -translate-y-1/2 items-center justify-center text-white opacity-0 transition duration-150 hover:bg-black/50 group-hover/row:opacity-100 md:flex',
        side === 'left' ? 'left-0 rounded-r-md bg-gradient-to-r from-black/60 to-transparent' : 'right-0 rounded-l-md bg-gradient-to-l from-black/60 to-transparent',
      )}
    >
      {side === 'left' ? <ChevronLeft size={30} /> : <ChevronRight size={30} />}
    </button>
  );
}
