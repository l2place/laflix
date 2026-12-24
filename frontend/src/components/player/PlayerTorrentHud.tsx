import { useMemo } from 'react';
import { useQuery } from '@tanstack/react-query';
import { ArrowDown, Users } from 'lucide-react';
import type { PlaybackSessionInfo, TorrentStatus } from '@/types/api';
import { api } from '@/lib/api';
import { clamp, cn, formatBytes } from '@/lib/utils';

function formatRate(bps: number): string {
  if (!Number.isFinite(bps) || bps <= 0) return '0 B/s';
  return `${formatBytes(bps)}/s`;
}

function formatTotal(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  return formatBytes(bytes);
}

const STATE_LABEL: Record<TorrentStatus['state'], string> = {
  fetchingMetadata: 'Fetching metadata',
  downloading: 'Downloading',
  completed: 'Completed',
  stopped: 'Stopped',
  error: 'Error',
};

/**
 * Torrent download HUD for torrent/magnet sessions: matches the active
 * session to a torrent by resolved stream URL (bridge URL) or info hash.
 */
export function PlayerTorrentHud({
  session,
  visible = true,
}: {
  session: PlaybackSessionInfo;
  visible?: boolean;
}) {
  const torrentsQuery = useQuery({
    queryKey: ['player-torrents'],
    queryFn: api.player.torrents,
    refetchInterval: 1500,
    refetchIntervalInBackground: true,
    staleTime: 0,
    retry: false,
  });

  const torrent = useMemo(() => {
    const list = torrentsQuery.data ?? [];
    const streamUrl = session.streamUrl;
    const hash = session.behaviorHints.videoHash?.toLowerCase() ?? null;
    return (
      list.find(
        (entry) =>
          (streamUrl !== null && entry.streamUrl === streamUrl) ||
          (hash !== null && entry.infoHash.toLowerCase() === hash),
      ) ?? null
    );
  }, [torrentsQuery.data, session.streamUrl, session.behaviorHints.videoHash]);

  if (!torrent) return null;

  const pct = Math.max(0, Math.min(100, Math.round(clamp(torrent.progress, 0, 1) * 100)));
  const name = torrent.name?.trim() || torrent.selectedFile?.name || session.sourceTitle;
  const peers =
    torrent.peers !== null ? `${torrent.peers} ${torrent.peers === 1 ? 'peer' : 'peers'}` : null;
  const stateLabel = STATE_LABEL[torrent.state];
  const stateTone =
    torrent.state === 'error'
      ? 'bg-brand/15 text-[#ff8b90]'
      : torrent.state === 'downloading' || torrent.state === 'fetchingMetadata'
        ? 'bg-white/[0.08] text-white/80'
        : 'bg-success/15 text-success';

  return (
    <aside
      aria-label="Torrent status"
      aria-hidden={!visible || undefined}
      className={cn(
        'glass-panel absolute left-3 top-[5.5rem] z-20 w-[min(280px,85vw)] rounded-xl px-3.5 py-3 text-xs shadow-lift transition-opacity duration-300 sm:left-6 sm:top-[5.25rem]',
        visible ? 'opacity-100' : 'pointer-events-none opacity-0',
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="truncate text-[0.68rem] font-semibold uppercase tracking-[0.14em] text-copy-secondary">
          Torrent
        </span>
        <span
          className={cn(
            'shrink-0 rounded px-1.5 py-0.5 text-[0.62rem] font-semibold uppercase tracking-[0.08em]',
            stateTone,
          )}
        >
          {stateLabel}
        </span>
      </div>

      <p
        className="mt-1.5 line-clamp-2 break-words text-[0.78rem] font-medium leading-snug text-white"
        title={name}
      >
        {name}
      </p>

      <div className="mt-2.5 flex items-center justify-between text-[0.72rem] text-copy-secondary">
        <span className="tabular-nums text-white/90">{pct}%</span>
        <span className="tabular-nums">
          {formatTotal(torrent.downloadedBytes)} / {formatTotal(torrent.totalBytes)}
        </span>
      </div>
      <div className="mt-1.5 h-1.5 overflow-hidden rounded-full bg-white/15">
        <div
          className="h-full rounded-full bg-brand transition-[width] duration-500"
          style={{ width: `${pct}%` }}
        />
      </div>

      <div className="mt-2.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-[0.72rem] text-copy-secondary">
        <span className="inline-flex items-center gap-1 tabular-nums">
          <ArrowDown className="h-3.5 w-3.5 text-success" aria-hidden />
          {formatRate(torrent.downloadSpeedBps)}
        </span>
        {peers ? (
          <span className="inline-flex items-center gap-1 tabular-nums">
            <Users className="h-3 w-3" aria-hidden />
            {peers}
          </span>
        ) : null}
      </div>

      {torrent.error ? (
        <p className="mt-2 break-words text-[0.7rem] leading-snug text-[#ff8b90]">{torrent.error}</p>
      ) : null}
    </aside>
  );
}
