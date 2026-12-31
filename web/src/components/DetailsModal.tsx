import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { createPortal } from 'react-dom';
import { Check, ChevronDown, ExternalLink, Info, ListPlus, Play, Plus, RotateCcw, Star, X } from 'lucide-react';
import clsx from 'clsx';
import { fetchMeta, fetchStreams } from '@/lib/addons';
import { useStore, metaKeyOf } from '@/lib/store';
import { fmtRuntime, parseStream, typeLabel } from '@/lib/format';
import type { MetaItem, ParsedStream, Stream, Video } from '@/lib/types';
import { Spinner, useModalLock } from './common';

type Filter = 'all' | 'playable' | 'torrent' | 'external';
type Sort = 'default' | 'seeders' | 'size' | 'quality';

function qualityRank(q?: string): number {
  const map: Record<string, number> = { '2160P': 6, '4K': 6, UHD: 6, '1440P': 5, REMUX: 5, '1080P': 4, 'WEB-DL': 3, BLURAY: 3, HDRIP: 3, '720P': 2, HD: 2, '480P': 1, SD: 1, CAM: 0 };
  return q ? (map[q] ?? 1) : 0;
}

export function DetailsModal() {
  const { details, closeDetails, enabledAddons, watchlist, favorites, history, progress, toggleWatchlist, toggleFavorite, markWatched, openDetails, startPlayback, toast, settings } = useStore();
  const navigate = useNavigate();
  const [meta, setMeta] = useState<MetaItem | null>(null);
  const [loadingMeta, setLoadingMeta] = useState(false);
  const [streams, setStreams] = useState<Stream[] | null>(null);
  const [loadingStreams, setLoadingStreams] = useState(false);
  const [streamsError, setStreamsError] = useState<string | null>(null);
  const [selectedEpisode, setSelectedEpisode] = useState<Video | null>(null);
  const [filter, setFilter] = useState<Filter>('all');
  const [sort, setSort] = useState<Sort>('default');
  const [showAll, setShowAll] = useState(false);
  const [season, setSeason] = useState<number>(1);
  const bodyRef = useRef<HTMLDivElement>(null);
  const openKey = details ? `${details.type}:${details.id}` : '';

  useModalLock(Boolean(details), closeDetails);

  // Reset per-title state when a new title opens.
  useEffect(() => {
    if (!details) return;
    setMeta(details.seed || null);
    setSelectedEpisode(null);
    setStreams(null);
    setStreamsError(null);
    setFilter('all');
    setSort('default');
    setShowAll(false);
    setLoadingMeta(true);
    let cancelled = false;
    fetchMeta(enabledAddons, details.type, details.id).then((full) => {
      if (cancelled) return;
      if (full) setMeta(full);
      setLoadingMeta(false);
    }).catch(() => { if (!cancelled) setLoadingMeta(false); });
    return () => { cancelled = true; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [openKey]);

  // Compose the series episode list and pick a starting episode.
  const episodes = useMemo(() => {
    if (!meta) return [] as Video[];
    const vids = (meta.videos || []).filter((v) => typeof v.season === 'number' && typeof v.episode === 'number' && (v.season || 0) > 0);
    return vids.sort((a, b) => (a.season! - b.season!) || (a.episode! - b.episode!));
  }, [meta]);

  const seasons = useMemo(() => {
    const set = new Set<number>();
    for (const e of episodes) set.add(e.season || 1);
    return Array.from(set).sort((a, b) => a - b);
  }, [episodes]);

  useEffect(() => {
    if (!meta || meta.type !== 'series' || !episodes.length || selectedEpisode) return;
    const keys = Object.keys(progress);
    // Resume the episode in progress for this series, else start at S1E1.
    const inProgress = episodes.find((e) => {
      const k = `${metaKeyOf(meta)}:${meta.id}:${e.season}:${e.episode}`;
      return progress[k] && progress[k].position > 5;
    });
    const first = inProgress || episodes[0];
    setSelectedEpisode(first);
    setSeason(first.season || 1);
  }, [meta, episodes, selectedEpisode, progress]);

  const activeId = useMemo(() => {
    if (!meta) return '';
    if (meta.type === 'series' && selectedEpisode) return `${meta.id}:${selectedEpisode.season}:${selectedEpisode.episode}`;
    return meta.id;
  }, [meta, selectedEpisode]);

  // Prefetch sources for the active title / episode.
  useEffect(() => {
    if (!meta || !activeId) return;
    if (meta.type === 'series' && !selectedEpisode) return;
    let cancelled = false;
    setLoadingStreams(true);
    setStreamsError(null);
    setStreams(null);
    setShowAll(false);
    fetchStreams(enabledAddons, meta.type, activeId).then((list) => {
      if (cancelled) return;
      setStreams(list);
      setLoadingStreams(false);
    }).catch((err) => {
      if (cancelled) return;
      setStreamsError(err instanceof Error ? err.message : 'Could not fetch sources');
      setStreams([]);
      setLoadingStreams(false);
    });
    return () => { cancelled = true; };
  }, [meta, activeId, enabledAddons, selectedEpisode]);

  const parsed = useMemo(() => {
    return (streams || []).map((stream, index) => ({ stream, index, info: parseStream(stream) }));
  }, [streams]);

  const filtered = useMemo(() => {
    let list = parsed.filter(({ info }) => {
      if (filter === 'all') return true;
      if (filter === 'playable') return info.kind === 'direct';
      if (filter === 'torrent') return info.kind === 'torrent';
      return info.kind === 'external' || info.kind === 'yt';
    });
    if (sort === 'seeders') list = [...list].sort((a, b) => (b.info.seeders ?? -1) - (a.info.seeders ?? -1));
    else if (sort === 'size') list = [...list].sort((a, b) => b.info.sizeBytes - a.info.sizeBytes);
    else if (sort === 'quality') list = [...list].sort((a, b) => qualityRank(b.info.quality) - qualityRank(a.info.quality));
    return list;
  }, [parsed, filter, sort]);

  const playable = parsed.find(({ info, stream }) => info.kind === 'direct' && Boolean(stream.url));
  const listKey = meta ? metaKeyOf(meta) : '';
  const inList = Boolean(watchlist[listKey]);
  const isFav = Boolean(favorites[listKey]);
  const watched = history.some((h) => h.meta && metaKeyOf(h.meta) === listKey);
  const episodeKeyFor = (e: Video) => `${listKey}:${meta?.id}:${e.season}:${e.episode}`;

  const launch = useCallback((entry: { stream: Stream; info: ParsedStream }) => {
    if (!meta) return;
    if (entry.info.kind === 'direct' && entry.stream.url) {
      startPlayback({
        meta,
        episode: meta.type === 'series' && selectedEpisode ? { season: selectedEpisode.season, episode: selectedEpisode.episode, title: selectedEpisode.title, id: activeId } : undefined,
        stream: entry.stream,
        addonName: entry.stream.addonName || 'Add-on',
        parsed: entry.info,
      });
      closeDetails();
      navigate('/player');
      return;
    }
    if (entry.stream.externalUrl) {
      window.open(entry.stream.externalUrl, '_blank', 'noopener,noreferrer');
      return;
    }
    if (entry.stream.ytId) {
      window.open(`https://www.youtube.com/watch?v=${entry.stream.ytId}`, '_blank', 'noopener,noreferrer');
      return;
    }
    toast('This source has no browser-playable URL.', 'err');
  }, [meta, selectedEpisode, activeId, startPlayback, closeDetails, navigate, toast]);

  const onPlayMain = () => {
    if (playable) { launch(playable); return; }
    if (loadingStreams) return;
    if (meta?.type === 'series' && !selectedEpisode) return;
    if (filtered.length === 0) { toast('No playable sources found for this title.', 'err'); return; }
    toast('No browser-playable source. Torrent sources need the desktop app.', 'err');
  };

  if (!details) return null;
  const displayType = meta?.type || details.type;
  const title = meta?.name || 'Loading…';
  const bg = meta?.background || meta?.poster;
  const metaVideosForSeason = episodes.filter((e) => (e.season || 1) === season);

  return createPortal(
    <div className="fixed inset-0 z-[100] flex items-start justify-center overflow-y-auto bg-black/80 p-0 sm:p-6" onMouseDown={(e) => { if (e.target === e.currentTarget) closeDetails(); }}>
      <div
        className="relative my-0 w-full max-w-[1220px] animate-riseIn overflow-hidden rounded-none border border-white/10 bg-[#181818] shadow-[0_30px_90px_rgba(0,0,0,0.75)] sm:my-4 sm:rounded-[14px]"
        role="dialog"
        aria-modal="true"
        aria-label={title}
      >
        <button type="button" onClick={closeDetails} aria-label="Close details" className="absolute right-4 top-4 z-20 flex h-10 w-10 items-center justify-center rounded-full bg-black/60 text-white transition hover:bg-black/85">
          <X size={20} />
        </button>

        {/* Hero */}
        <div className="relative min-h-[300px] sm:min-h-[380px]">
          {bg ? (
            <img src={bg} alt="" referrerPolicy="no-referrer" className="absolute inset-0 h-full w-full object-cover object-top" onError={(e) => { (e.currentTarget as HTMLImageElement).style.display = 'none'; }} />
          ) : (
            <div className="absolute inset-0 bg-gradient-to-br from-[#2a1a1a] to-[#141414]" />
          )}
          <div className="absolute inset-0 bg-gradient-to-r from-[#181818] via-[#181818]/70 to-transparent" />
          <div className="absolute inset-0 bg-gradient-to-t from-[#181818] via-[#181818]/30 to-transparent" />
          <div className="relative flex min-h-[300px] flex-col justify-end px-5 pb-6 pt-16 sm:min-h-[380px] sm:px-10 sm:pb-8">
            <h2 className="max-w-[70%] font-display text-[2.1rem] leading-[1.02] text-white text-shadow-hero sm:text-[3rem]">{title}</h2>
            <div className="mt-4 flex flex-wrap items-center gap-2.5">
              <button
                type="button"
                onClick={onPlayMain}
                className="inline-flex items-center gap-2 rounded-[6px] bg-white px-5 py-2.5 text-[0.95rem] font-semibold text-[#141414] transition hover:bg-white/85"
              >
                <Play size={17} fill="currentColor" /> Play
              </button>
              <IconRound active={inList} onClick={() => meta && toggleWatchlist(meta)} label={inList ? 'Remove from My List' : 'Add to My List'}>
                {inList ? <Check size={18} /> : <Plus size={18} />}
              </IconRound>
              <IconRound active={isFav} onClick={() => meta && toggleFavorite(meta)} label={isFav ? 'Remove from Favorites' : 'Add to Favorites'}>
                <Star size={17} fill={isFav ? 'currentColor' : 'none'} />
              </IconRound>
              <IconRound active={watched} onClick={() => { if (!meta) return; markWatched(meta, selectedEpisode ? { season: selectedEpisode.season, episode: selectedEpisode.episode, title: selectedEpisode.title, id: activeId } : undefined); toast(watched ? 'Removed from history' : 'Marked as watched'); }} label="Toggle watched">
                <Check size={18} />
              </IconRound>
            </div>
            <div className="mt-3.5 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[0.82rem] text-muted">
              <span className={clsx('rounded-[3px] border px-1.5 py-[1px] text-[0.62rem] font-bold uppercase tracking-[0.12em]', displayType === 'series' ? 'border-[#46d369]/60 text-[#46d369]' : 'border-[#46d369]/50 text-[#46d369]')}>
                {displayType === 'series' ? 'Series' : 'Film'}
              </span>
              {meta?.releaseInfo && <span>{meta.releaseInfo}</span>}
              {meta?.runtime && <><Dot /><span>{fmtRuntime(meta.runtime)}</span></>}
              {meta?.imdbRating && <><Dot /><span>IMDb {meta.imdbRating}</span></>}
            </div>
          </div>
        </div>

        {/* Body */}
        <div ref={bodyRef} className="px-5 pb-8 pt-5 sm:px-10">
          <div className="grid gap-6 md:grid-cols-[minmax(0,1.35fr)_minmax(0,1fr)]">
            <div>
              {loadingMeta && !meta?.description ? (
                <div className="space-y-2">
                  <div className="skeleton h-4 w-full rounded" />
                  <div className="skeleton h-4 w-[92%] rounded" />
                  <div className="skeleton h-4 w-[70%] rounded" />
                </div>
              ) : (
                <p className="text-[0.92rem] leading-relaxed text-copy whitespace-pre-line">{meta?.description || 'No description available for this title.'}</p>
              )}
              {meta?.awards && <p className="mt-3 text-[0.82rem] text-dim">{meta.awards}</p>}
            </div>
            <div className="space-y-1.5 text-[0.86rem]">
              {meta?.genres?.length ? <MetaLine label="Genres" value={meta.genres.join(', ')} /> : null}
              {meta?.director?.length ? <MetaLine label="Director" value={Array.isArray(meta.director) ? meta.director.join(', ') : meta.director} /> : null}
              {meta?.writer?.length ? <MetaLine label="Writer" value={Array.isArray(meta.writer) ? meta.writer.join(', ') : meta.writer} /> : null}
              {meta?.cast?.length ? <MetaLine label="Cast" value={meta.cast.slice(0, 8).join(', ')} /> : null}
              {meta?.country && <MetaLine label="Country" value={meta.country} />}
            </div>
          </div>

          {/* Episodes */}
          {displayType === 'series' && (
            <div className="mt-8">
              <div className="flex flex-wrap items-center justify-between gap-3 border-b border-white/10 pb-3">
                <h3 className="text-[1.35rem] font-semibold text-white">Episodes</h3>
                {seasons.length > 0 && (
                  <div className="flex items-center gap-2">
                    <SeasonSelect seasons={seasons} value={season} onChange={setSeason} />
                  </div>
                )}
              </div>
              {episodes.length === 0 ? (
                <p className="py-6 text-[0.9rem] text-muted">{loadingMeta ? 'Loading episodes…' : 'No episode list available from the metadata add-on.'}</p>
              ) : (
                <div className="mt-3 max-h-[390px] space-y-1.5 overflow-y-auto pr-1 scrollbar-thin">
                  {metaVideosForSeason.map((ep) => {
                    const epKey = episodeKeyFor(ep);
                    const prog = progress[epKey];
                    const active = selectedEpisode?.season === ep.season && selectedEpisode?.episode === ep.episode;
                    return (
                      <button
                        key={ep.id || `${ep.season}-${ep.episode}`}
                        type="button"
                        onClick={() => { setSelectedEpisode(ep); }}
                        className={clsx(
                          'flex w-full items-center gap-3.5 rounded-[8px] border px-2.5 py-2.5 text-left transition sm:gap-4 sm:px-3',
                          active ? 'border-accent/60 bg-white/[0.06]' : 'border-transparent hover:border-white/10 hover:bg-white/[0.04]',
                        )}
                      >
                        <span className="flex h-[62px] w-[110px] shrink-0 items-center justify-center overflow-hidden rounded-[5px] bg-[#222] text-[0.8rem] font-semibold text-white/80">
                          {ep.thumbnail ? (
                            <img src={ep.thumbnail} alt="" loading="lazy" referrerPolicy="no-referrer" className="h-full w-full object-cover" onError={(e) => { (e.currentTarget as HTMLImageElement).style.display = 'none'; }} />
                          ) : (
                            <span>{ep.episode}</span>
                          )}
                        </span>
                        <span className="min-w-0 flex-1">
                          <span className="block truncate text-[0.92rem] font-semibold text-white">{ep.episode}. {ep.title || `Episode ${ep.episode}`}</span>
                          {ep.released && <span className="mt-0.5 block text-[0.74rem] text-dim">{ep.released.slice(0, 10)}</span>}
                          {ep.overview && <span className="line-clamp-2 mt-0.5 block text-[0.8rem] leading-snug text-muted">{ep.overview}</span>}
                          {prog && prog.duration > 0 && (
                            <span className="mt-1.5 block h-[3px] w-full max-w-[230px] rounded bg-white/15">
                              <span className="block h-full rounded bg-accent" style={{ width: `${Math.min(100, (prog.position / prog.duration) * 100)}%` }} />
                            </span>
                          )}
                        </span>
                        {active && <Play size={16} className="shrink-0 text-accent" fill="currentColor" />}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          )}

          {/* Sources */}
          <div className="mt-8 border-t border-white/10 pt-5">
            <div className="flex flex-wrap items-end justify-between gap-3">
              <div>
                <h3 className="text-[1.35rem] font-semibold text-white">Sources</h3>
                <p className="mt-0.5 text-[0.82rem] text-muted">
                  {meta?.name || title}
                  {meta?.type === 'series' && selectedEpisode ? ` · S${selectedEpisode.season} E${selectedEpisode.episode}` : ''}
                </p>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <div className="flex overflow-hidden rounded-[6px] border border-white/12">
                  {(['all', 'playable', 'torrent', 'external'] as Filter[]).map((f) => (
                    <button
                      key={f}
                      type="button"
                      onClick={() => { setFilter(f); setShowAll(false); }}
                      className={clsx(
                        'px-2.5 py-1.5 text-[0.74rem] font-semibold capitalize transition',
                        filter === f ? 'bg-white text-[#141414]' : 'bg-white/[0.04] text-muted hover:bg-white/[0.09] hover:text-white',
                      )}
                    >
                      {f === 'playable' ? 'Playable' : f === 'all' ? 'All' : f === 'torrent' ? 'Torrent' : 'External'}
                    </button>
                  ))}
                </div>
                <SortSelect value={sort} onChange={setSort} />
              </div>
            </div>

            {loadingStreams ? (
              <div className="flex items-center justify-center gap-3 py-12 text-[0.9rem] text-muted">
                <Spinner /> Fetching sources from your add-ons…
              </div>
            ) : streamsError ? (
              <div className="mt-4 rounded-[8px] border border-err/25 bg-err/[0.06] px-4 py-4 text-[0.88rem] text-err">
                Could not reach a stream add-on: {streamsError}
              </div>
            ) : filtered.length === 0 ? (
              <div className="mt-4 flex flex-col items-center gap-3 rounded-[10px] border border-dashed border-white/12 bg-white/[0.02] px-4 py-10 text-center">
                <Info size={20} className="text-dim" />
                <p className="max-w-md text-[0.9rem] text-muted">
                  {parsed.length === 0
                    ? 'No sources found. Install a stream add-on (for example Torrentio) from the Add-ons page, or try another title.'
                    : 'No sources match this filter.'}
                </p>
                {parsed.length === 0 && (
                  <button type="button" onClick={() => { closeDetails(); navigate('/addons'); }} className="btn-ghost text-[0.82rem]">Browse add-ons</button>
                )}
              </div>
            ) : (
              <>
                <p className="mt-2 text-[0.76rem] text-dim">{filtered.length} {filtered.length === 1 ? 'source' : 'sources'}</p>
                <div className="mt-2 space-y-2">
                  {(showAll ? filtered : filtered.slice(0, 40)).map(({ stream, info, index }) => (
                    <SourceRow key={index} stream={stream} info={info} onPlay={() => launch({ stream, info })} />
                  ))}
                </div>
                {filtered.length > 40 && !showAll && (
                  <button type="button" onClick={() => setShowAll(true)} className="btn-ghost mt-3 w-full">
                    Show all {filtered.length} sources
                  </button>
                )}
              </>
            )}
          </div>
        </div>
      </div>
    </div>,
    document.body,
  );
}

function Dot() {
  return <span className="text-dim">·</span>;
}

function MetaLine({ label, value }: { label: string; value: string }) {
  return (
    <p className="leading-snug">
      <span className="text-dim">{label}: </span>
      <span className="text-copy">{value}</span>
    </p>
  );
}

function IconRound({ children, onClick, active, label }: { children: React.ReactNode; onClick: () => void; active?: boolean; label: string }) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={label}
      title={label}
      className={clsx(
        'flex h-10 w-10 items-center justify-center rounded-full border transition',
        active ? 'border-accent bg-accent text-white' : 'border-white/25 bg-black/45 text-white hover:border-white/60 hover:bg-black/70',
      )}
    >
      {children}
    </button>
  );
}

function SeasonSelect({ seasons, value, onChange }: { seasons: number[]; value: number; onChange: (v: number) => void }) {
  return (
    <div className="relative">
      <select
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        aria-label="Season"
        className="appearance-none rounded-[6px] border border-white/15 bg-[#222] py-1.5 pl-3 pr-8 text-[0.82rem] font-medium text-white focus:border-white/40 focus:outline-none"
      >
        {seasons.map((s) => <option key={s} value={s}>Season {s}</option>)}
      </select>
      <ChevronDown size={14} className="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 text-muted" />
    </div>
  );
}

function SortSelect({ value, onChange }: { value: Sort; onChange: (v: Sort) => void }) {
  return (
    <div className="relative">
      <select
        value={value}
        onChange={(e) => onChange(e.target.value as Sort)}
        aria-label="Sort sources"
        className="appearance-none rounded-[6px] border border-white/12 bg-[#202020] py-1.5 pl-3 pr-7 text-[0.74rem] font-medium capitalize text-copy focus:outline-none"
      >
        <option value="default">Sort: Default</option>
        <option value="seeders">Seeders</option>
        <option value="size">Size</option>
        <option value="quality">Quality</option>
      </select>
      <ChevronDown size={13} className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-muted" />
    </div>
  );
}

function SourceRow({ stream, info, onPlay }: { stream: Stream; info: ParsedStream; onPlay: () => void }) {
  const title = info.fileName || stream.title?.split('\n').filter((l) => l && !/[👤💾⚙️]/.test(l))[0]?.trim() || stream.name?.split('\n')[0] || (info.kind === 'torrent' ? 'Torrent stream' : info.kind === 'external' ? 'External link' : 'Direct stream');
  const isDirect = info.kind === 'direct' && Boolean(stream.url);
  return (
    <div className="flex flex-col gap-3 rounded-[8px] border border-white/[0.08] bg-[#1e1e1e] px-3.5 py-3 transition hover:border-white/20 sm:flex-row sm:items-center">
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="chip-red">{stream.addonName || 'Add-on'}</span>
          {info.quality && <span className="chip">{info.quality}</span>}
          {info.kind === 'torrent' && <span className="chip">Torrent</span>}
          {typeof info.seeders === 'number' && <span className="chip">Seeders {info.seeders}</span>}
          {info.size && <span className="chip">{info.size}</span>}
          {info.tracker && <span className="chip max-w-[190px] truncate normal-case tracking-normal">{info.tracker}</span>}
          {info.languages.slice(0, 2).map((l) => <span key={l} className="chip">{l}</span>)}
        </div>
        <p className="mt-2 truncate text-[0.9rem] font-medium text-white" title={title}>{title}</p>
        <p className="mt-0.5 flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[0.76rem] text-muted">
          {info.seeders !== undefined && <span>Seeders {info.seeders}</span>}
          {info.size && <span>{info.size}</span>}
          {info.tracker && <span>{info.tracker}</span>}
          {!info.seeders && !info.size && !info.tracker && <span>{stream.description || (isDirect ? 'Direct browser-playable URL' : info.kind === 'torrent' ? 'info-hash source' : 'external link')}</span>}
        </p>
      </div>
      <div className="shrink-0">
        {isDirect ? (
          <button type="button" onClick={onPlay} className="btn bg-white px-4 py-2 text-[0.84rem] font-semibold text-[#141414] hover:bg-white/85">
            <Play size={14} fill="currentColor" /> Play
          </button>
        ) : info.kind === 'external' && stream.externalUrl ? (
          <button type="button" onClick={onPlay} className="btn-outline px-4 py-2 text-[0.82rem]">
            <ExternalLink size={14} /> External
          </button>
        ) : info.kind === 'yt' && stream.ytId ? (
          <button type="button" onClick={onPlay} className="btn-outline px-4 py-2 text-[0.82rem]">
            <ExternalLink size={14} /> YouTube
          </button>
        ) : (
          <button type="button" disabled className="btn cursor-not-allowed border border-white/10 bg-white/[0.03] px-4 py-2 text-[0.8rem] text-dim" title="Torrent streaming needs the native LAFLIX desktop app (librqbit). Browsers cannot join the swarm here.">
            Torrent · desktop
          </button>
        )}
      </div>
    </div>
  );
}
