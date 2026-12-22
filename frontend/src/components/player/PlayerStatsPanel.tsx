import { Activity } from 'lucide-react';
import type { MediaTrack, PlayerState } from '@/types/api';

function trackLabel(track: MediaTrack | null): string {
  if (!track) return '—';
  const name = track.title?.trim() || track.lang?.trim() || track.id;
  if (track.title?.trim() && track.lang?.trim()) return `${name} (${track.lang.trim()})`;
  return name;
}

function StatRow({
  label,
  value,
  mono = false,
}: {
  label: string;
  value: string;
  mono?: boolean;
}) {
  return (
    <div className="flex items-start justify-between gap-3 border-b border-white/[0.05] py-1.5 last:border-b-0 last:pb-0">
      <span className="shrink-0 text-copy-muted">{label}</span>
      <span className={`min-w-0 break-words text-right text-white/90${mono ? ' font-mono text-[0.68rem]' : ''}`}>
        {value}
      </span>
    </div>
  );
}

export function PlayerStatsPanel({ state }: { state: PlayerState }) {
  const selectedVideo = state.tracks.find((track) => track.kind === 'video' && track.selected) ?? null;
  const selectedAudio = state.tracks.find((track) => track.kind === 'audio' && track.selected) ?? null;
  const selectedSubtitle =
    state.tracks.find((track) => track.kind === 'subtitle' && track.selected) ?? null;

  const paused = state.paused || state.status === 'paused';
  const statusText =
    state.status === 'playing' && paused ? 'paused' : state.status;

  const engine = `${state.engineName}${state.engineVersion ? ` ${state.engineVersion}` : ''}`;
  const resolution =
    state.videoWidth !== null && state.videoHeight !== null
      ? `${state.videoWidth} × ${state.videoHeight}`
      : null;
  const videoCodec = selectedVideo
    ? [selectedVideo.codec, selectedVideo.title?.trim() || selectedVideo.lang?.trim() || null]
        .filter((part): part is string => Boolean(part))
        .join(' · ') || selectedVideo.id
    : null;

  return (
    <aside
      aria-label="Playback statistics"
      className="glass-panel scrollbar-thin absolute right-3 top-[5.5rem] z-20 max-h-[min(60vh,440px)] w-[min(310px,90vw)] overflow-y-auto rounded-xl p-3.5 text-xs shadow-lift sm:right-6 sm:top-[5.25rem]"
    >
      <div className="mb-2 flex items-center gap-2 text-[0.68rem] font-semibold uppercase tracking-[0.16em] text-copy-secondary">
        <Activity className="h-3.5 w-3.5" aria-hidden />
        Playback stats
      </div>
      <div>
        <StatRow label="Engine" value={engine} />
        {state.enginePath ? <StatRow label="Engine path" value={state.enginePath} mono /> : null}
        <StatRow label="Status" value={statusText} />
        <StatRow label="Resolution" value={resolution ?? '—'} />
        <StatRow
          label="Dropped frames"
          value={state.droppedFrames !== null ? state.droppedFrames.toLocaleString() : '—'}
        />
        <StatRow
          label="Cache"
          value={state.cacheSeconds !== null ? `${state.cacheSeconds.toFixed(1)} s` : '—'}
        />
        <StatRow label="Speed" value={`${state.speed}×`} />
        <StatRow label="Volume" value={`${Math.round(state.volume)}%${state.muted ? ' · muted' : ''}`} />
        <StatRow label="Aspect" value={state.aspectRatio ?? 'auto'} />
        <StatRow label="Video" value={videoCodec ?? '—'} />
        <StatRow label="Audio codec" value={selectedAudio?.codec ?? '—'} />
        <StatRow label="Audio track" value={trackLabel(selectedAudio)} />
        <StatRow label="Subtitle track" value={selectedSubtitle ? trackLabel(selectedSubtitle) : 'Off'} />
      </div>
    </aside>
  );
}
