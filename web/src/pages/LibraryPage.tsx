import { useMemo, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { Check, Clock, History, Play, Star, Trash2 } from 'lucide-react';
import clsx from 'clsx';
import { useStore } from '@/lib/store';
import { fmtTime, yearOf } from '@/lib/format';
import type { LibraryEntry } from '@/lib/types';
import { EmptyState, PosterCard } from '@/components/common';

type Tab = 'list' | 'favorites' | 'history';

export default function LibraryPage() {
  const { watchlist, favorites, history, progress, openDetails, toggleWatchlist, toggleFavorite, clearHistory, markWatched, toast } = useStore();
  const navigate = useNavigate();
  const [tab, setTab] = useState<Tab>('list');

  const lists = useMemo(() => ({
    list: Object.values(watchlist).sort((a, b) => b.addedAt - a.addedAt),
    favorites: Object.values(favorites).sort((a, b) => b.addedAt - a.addedAt),
  }), [watchlist, favorites]);

  const activeEntries: LibraryEntry[] = tab === 'favorites' ? lists.favorites : lists.list;

  return (
    <div className="container-page pb-20 pt-[92px]">
      <h1 className="page-title">My List</h1>
      <p className="page-sub">Everything you've saved and watched, stored only in this browser.</p>

      <div className="mt-5 flex flex-wrap gap-1.5">
        <TabPill active={tab === 'list'} onClick={() => setTab('list')} icon={<Check size={15} />} label="My List" count={lists.list.length} />
        <TabPill active={tab === 'favorites'} onClick={() => setTab('favorites')} icon={<Star size={15} />} label="Favorites" count={lists.favorites.length} />
        <TabPill active={tab === 'history'} onClick={() => setTab('history')} icon={<History size={15} />} label="History" count={history.length} />
      </div>

      {tab === 'history' ? (
        history.length === 0 ? (
          <EmptyState title="No watch history yet" body="Titles you start playing show up here with their resume point." action={<button type="button" className="btn-primary" onClick={() => navigate('/discover')}>Find something to watch</button>} />
        ) : (
          <div className="mt-6">
            <div className="mb-3 flex justify-end">
              <button type="button" onClick={() => { clearHistory(); toast('Watch history cleared'); }} className="btn-ghost px-3 py-1.5 text-[0.8rem]">
                <Trash2 size={14} /> Clear history
              </button>
            </div>
            <div className="space-y-2">
              {history.map((h) => {
                const ratio = h.duration > 0 ? Math.min(1, h.position / h.duration) : 0;
                return (
                  <div key={h.key} className="flex items-center gap-3.5 rounded-[8px] border border-white/[0.07] bg-surface px-3 py-2.5 transition hover:border-white/20 sm:gap-4">
                    <button type="button" onClick={() => openDetails(h.meta)} className="relative h-[60px] w-[104px] shrink-0 overflow-hidden rounded-[5px] bg-[#222]">
                      {(h.meta.background || h.meta.poster) ? (
                        <img src={h.meta.background || h.meta.poster} alt="" loading="lazy" referrerPolicy="no-referrer" className="h-full w-full object-cover" />
                      ) : (
                        <span className="flex h-full w-full items-center justify-center font-display text-lg text-white/25">{h.meta.name.slice(0, 1)}</span>
                      )}
                      {ratio > 0 && <span className="absolute inset-x-0 bottom-0 h-[3px] bg-white/20"><span className="block h-full bg-accent" style={{ width: `${ratio * 100}%` }} /></span>}
                    </button>
                    <div className="min-w-0 flex-1">
                      <button type="button" onClick={() => openDetails(h.meta)} className="block max-w-full truncate text-left text-[0.94rem] font-semibold text-white hover:underline">{h.meta.name}</button>
                      <p className="mt-0.5 truncate text-[0.78rem] text-muted">
                        {h.episode ? `S${h.episode.season} E${h.episode.episode}${h.episode.title ? ` · ${h.episode.title}` : ''} · ` : ''}
                        {h.duration > 0 ? `${fmtTime(h.position)} / ${fmtTime(h.duration)}` : yearOf(h.meta)}
                      </p>
                      <p className="mt-0.5 flex items-center gap-1.5 text-[0.72rem] text-dim">
                        <Clock size={11} /> {new Date(h.watchedAt).toLocaleString()}
                      </p>
                    </div>
                    <button type="button" onClick={() => openDetails(h.meta)} className="btn-ghost shrink-0 px-3 py-1.5 text-[0.8rem]">
                      <Play size={13} fill="currentColor" /> Resume
                    </button>
                  </div>
                );
              })}
            </div>
          </div>
        )
      ) : activeEntries.length === 0 ? (
        <EmptyState
          title={tab === 'favorites' ? 'No favorites yet' : 'Your list is empty'}
          body={tab === 'favorites' ? 'Tap the star on any title to keep your favorites here.' : 'Add films and series with the + button to save them here.'}
          action={<button type="button" className="btn-primary" onClick={() => navigate('/discover')}>Find something to watch</button>}
        />
      ) : (
        <div className="mt-6 grid grid-cols-3 gap-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-8">
          {activeEntries.map((entry) => {
            const pk = entry.key;
            const progEntry = Object.values(progress).find((p) => `${p.meta.type}:${p.meta.id}` === pk && p.duration > 0);
            const ratio = progEntry && progEntry.duration > 0 ? progEntry.position / progEntry.duration : undefined;
            return (
              <div key={entry.key} className="group/item relative">
                <PosterCard
                  meta={entry.meta}
                  onOpen={openDetails}
                  className="!w-full"
                  progress={ratio}
                  inList={tab === 'list' ? true : Boolean(watchlist[pk])}
                  onToggleList={tab === 'list' ? toggleWatchlist : toggleWatchlist}
                />
                {tab === 'favorites' && (
                  <button
                    type="button"
                    onClick={() => toggleFavorite(entry.meta)}
                    aria-label="Remove from favorites"
                    className="absolute right-1.5 top-1.5 z-10 flex h-7 w-7 items-center justify-center rounded-full bg-black/70 text-yellow-400 opacity-0 transition hover:bg-black group-hover/item:opacity-100"
                  >
                    <Star size={14} fill="currentColor" />
                  </button>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

function TabPill({ active, onClick, icon, label, count }: { active: boolean; onClick: () => void; icon: React.ReactNode; label: string; count: number }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={clsx(
        'inline-flex items-center gap-1.5 rounded-full px-3.5 py-1.5 text-[0.84rem] font-semibold transition',
        active ? 'bg-white text-[#141414]' : 'bg-white/[0.07] text-copy hover:bg-white/[0.13]',
      )}
    >
      {icon}
      {label}
      <span className={clsx('ml-0.5 rounded-full px-1.5 text-[0.7rem]', active ? 'bg-black/10 text-[#141414]' : 'bg-white/10 text-muted')}>{count}</span>
    </button>
  );
}
