import type { ReactNode } from 'react';
import { Link } from 'react-router-dom';
import { useQuery } from '@tanstack/react-query';
import { Check, ChevronRight, Loader2, Plus, RefreshCw } from 'lucide-react';
import type {
  MediaTrack,
  PlaybackSessionInfo,
  PlayerCommand,
  PlayerState,
  SubtitleTrack,
} from '@/types/api';
import { api, errorMessage } from '@/lib/api';
import { cn } from '@/lib/utils';
import { Skeleton } from '@/components/ui/States';

export type PlayerMenuKind = 'speed' | 'audio' | 'subtitle' | 'aspect';

const SPEED_OPTIONS = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2];

const ASPECT_OPTIONS: { value: string; label: string }[] = [
  { value: 'auto', label: 'Auto' },
  { value: '16:9', label: '16:9' },
  { value: '4:3', label: '4:3' },
  { value: '21:9', label: '21:9' },
  { value: 'fill', label: 'Fill' },
];

export function formatSpeed(speed: number): string {
  return `${Number.isInteger(speed) ? speed : speed.toFixed(2).replace(/0+$/, '').replace(/\.$/, '')}×`;
}

function MenuHeading({ children }: { children: ReactNode }) {
  return (
    <p className="px-3 pb-1.5 pt-1 text-[0.68rem] font-semibold uppercase tracking-[0.16em] text-copy-muted">
      {children}
    </p>
  );
}

function MenuOption({
  title,
  subtitle,
  active = false,
  radio = true,
  trailing,
  onClick,
}: {
  title: string;
  subtitle?: string | null;
  active?: boolean;
  radio?: boolean;
  trailing?: ReactNode;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      role={radio ? 'menuitemradio' : 'menuitem'}
      aria-checked={radio ? active : undefined}
      data-focusable="true"
      onClick={onClick}
      className={cn(
        'flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-left text-sm transition-colors',
        active
          ? 'bg-white/[0.1] text-white'
          : 'text-copy-secondary hover:bg-white/[0.06] hover:text-white',
      )}
    >
      <span className="min-w-0 flex-1">
        <span className="block truncate font-medium">{title}</span>
        {subtitle ? (
          <span className="mt-0.5 block truncate text-[0.7rem] leading-snug text-copy-muted">
            {subtitle}
          </span>
        ) : null}
      </span>
      {trailing}
      {radio ? (
        <Check
          className={cn(
            'h-4 w-4 shrink-0 text-brand transition-opacity',
            active ? 'opacity-100' : 'opacity-0',
          )}
          aria-hidden
        />
      ) : (
        <ChevronRight className="h-4 w-4 shrink-0 text-copy-muted" aria-hidden />
      )}
    </button>
  );
}

function MenuEmpty({ children }: { children: ReactNode }) {
  return <p className="px-3 pb-2 pt-1 text-xs leading-relaxed text-copy-muted">{children}</p>;
}

export function normalizeAspect(current: string | null): string {
  const value = current?.trim().toLowerCase();
  return !value || value === 'auto' ? 'auto' : value;
}

function audioTrackLabel(track: MediaTrack, index: number): string {
  return track.title?.trim() || track.lang?.trim() || `Audio ${index + 1}`;
}

function trackSubtitle(track: MediaTrack, label: string): string | null {
  const parts = [
    track.lang?.trim() && track.lang.trim() !== label ? track.lang.trim() : null,
    track.codec?.trim() || null,
    track.default ? 'Default' : null,
    track.external ? 'External' : null,
  ].filter((part): part is string => Boolean(part));
  return parts.length > 0 ? parts.join(' · ') : null;
}

function SpeedMenu({ current, onPick }: { current: number; onPick: (speed: number) => void }) {
  return (
    <>
      <MenuHeading>Playback speed</MenuHeading>
      {SPEED_OPTIONS.map((speed) => (
        <MenuOption
          key={speed}
          active={Math.abs(current - speed) < 0.01}
          title={speed === 1 ? '1× · Normal' : formatSpeed(speed)}
          onClick={() => onPick(speed)}
        />
      ))}
    </>
  );
}

function AspectMenu({ current, onPick }: { current: string | null; onPick: (ratio: string) => void }) {
  const active = normalizeAspect(current);
  return (
    <>
      <MenuHeading>Aspect ratio</MenuHeading>
      {ASPECT_OPTIONS.map((option) => (
        <MenuOption
          key={option.value}
          active={active === option.value}
          title={option.label}
          onClick={() => onPick(option.value)}
        />
      ))}
    </>
  );
}

function AudioMenu({
  tracks,
  onPick,
}: {
  tracks: MediaTrack[];
  onPick: (id: string) => void;
}) {
  const audio = tracks.filter((track) => track.kind === 'audio');
  return (
    <>
      <MenuHeading>Audio track</MenuHeading>
      {audio.length === 0 ? (
        <MenuEmpty>No tracks reported yet.</MenuEmpty>
      ) : (
        audio.map((track, index) => {
          const label = audioTrackLabel(track, index);
          return (
            <MenuOption
              key={track.id}
              active={track.selected}
              title={label}
              subtitle={trackSubtitle(track, label)}
              onClick={() => onPick(track.id)}
            />
          );
        })
      )}
    </>
  );
}

function ExternalSubtitleRow({
  track,
  onAdd,
}: {
  track: SubtitleTrack;
  onAdd: (track: SubtitleTrack) => void;
}) {
  const label = track.label?.trim() || track.lang?.trim() || 'Subtitle';
  const subtitle = [track.lang?.trim(), track.addonName?.trim(), track.format?.trim()]
    .filter((part): part is string => Boolean(part && part !== label))
    .join(' · ');
  return (
    <MenuOption
      radio={false}
      title={label}
      subtitle={subtitle || null}
      trailing={<Plus className="h-3.5 w-3.5 shrink-0 text-copy-muted" aria-hidden />}
      onClick={() => onAdd(track)}
    />
  );
}

function SubtitleMenu({
  session,
  tracks,
  onPickInternal,
  onAddExternal,
}: {
  session: PlaybackSessionInfo;
  tracks: MediaTrack[];
  onPickInternal: (id: string) => void;
  onAddExternal: (track: SubtitleTrack) => void;
}) {
  const internal = tracks.filter((track) => track.kind === 'subtitle');
  const hasSelected = internal.some((track) => track.selected);

  const subtitleQuery = useQuery({
    queryKey: ['subtitle-tracks', session.sessionId],
    queryFn: () =>
      api.streams.subtitles({
        type: session.mediaType,
        id: session.mediaId,
        season: session.season,
        episode: session.episode,
        episodeId: session.episodeId,
        videoHash: session.behaviorHints.videoHash,
        videoSize: session.behaviorHints.videoSize,
        filename: session.behaviorHints.filename,
      }),
    staleTime: 0,
    retry: false,
  });

  const externalTracks = subtitleQuery.data ?? [];

  return (
    <>
      <MenuHeading>Subtitles</MenuHeading>
      <MenuOption active={!hasSelected} title="Off" onClick={() => onPickInternal('no')} />
      {internal.length === 0 ? (
        <MenuEmpty>No tracks reported yet.</MenuEmpty>
      ) : (
        internal.map((track, index) => {
          const label = track.title?.trim() || track.lang?.trim() || `Subtitle ${index + 1}`;
          return (
            <MenuOption
              key={track.id}
              active={track.selected}
              title={label}
              subtitle={trackSubtitle(track, label)}
              onClick={() => onPickInternal(track.id)}
            />
          );
        })
      )}

      <div className="my-1.5 h-px bg-white/[0.07]" />
      <MenuHeading>External subtitles</MenuHeading>

      {subtitleQuery.isPending ? (
        <div className="space-y-2 px-3 pb-2 pt-1" aria-busy="true">
          <p className="flex items-center gap-2 text-xs text-copy-secondary">
            <Loader2 className="h-3.5 w-3.5 animate-spin" aria-hidden />
            Searching subtitle add-ons…
          </p>
          <Skeleton className="h-4 w-2/3" />
          <Skeleton className="h-4 w-1/2" />
        </div>
      ) : subtitleQuery.isError ? (
        <div className="space-y-2 px-3 pb-2 pt-1">
          <p className="text-xs leading-relaxed text-[#ff8b90]">
            {errorMessage(subtitleQuery.error)}
          </p>
          <button
            type="button"
            onClick={() => void subtitleQuery.refetch()}
            className="inline-flex items-center gap-1.5 text-xs font-semibold text-white hover:underline"
          >
            <RefreshCw className="h-3 w-3" aria-hidden />
            Retry subtitle search
          </button>
        </div>
      ) : externalTracks.length === 0 ? (
        <div className="space-y-1.5 px-3 pb-2 pt-1">
          <p className="text-xs leading-relaxed text-copy-muted">
            No subtitle add-on results — install OpenSubtitles v3 in Add-ons.
          </p>
          <Link
            to="/addons"
            className="inline-flex items-center gap-1 text-xs font-semibold text-white hover:underline"
          >
            Open Add-ons
            <ChevronRight className="h-3 w-3" aria-hidden />
          </Link>
        </div>
      ) : (
        externalTracks.map((track) => (
          <ExternalSubtitleRow key={track.id} track={track} onAdd={onAddExternal} />
        ))
      )}
    </>
  );
}

export function PlayerMenuContent({
  kind,
  state,
  session,
  onCommand,
  onCloseMenu,
}: {
  kind: PlayerMenuKind;
  state: PlayerState;
  session: PlaybackSessionInfo;
  onCommand: (command: PlayerCommand) => void;
  onCloseMenu: () => void;
}) {
  switch (kind) {
    case 'speed':
      return (
        <SpeedMenu
          current={state.speed}
          onPick={(speed) => {
            onCommand({ action: 'setSpeed', speed });
            onCloseMenu();
          }}
        />
      );
    case 'aspect':
      return (
        <AspectMenu
          current={state.aspectRatio}
          onPick={(ratio) => {
            onCommand({ action: 'setAspectRatio', ratio });
            onCloseMenu();
          }}
        />
      );
    case 'audio':
      return (
        <AudioMenu
          tracks={state.tracks}
          onPick={(id) => {
            onCommand({ action: 'setAudioTrack', id });
            onCloseMenu();
          }}
        />
      );
    case 'subtitle':
      return (
        <SubtitleMenu
          session={session}
          tracks={state.tracks}
          onPickInternal={(id) => {
            onCommand({ action: 'setSubtitleTrack', id });
            onCloseMenu();
          }}
          onAddExternal={(track) => {
            const label = track.label?.trim() || track.lang?.trim() || 'Subtitle';
            onCommand({
              action: 'addSubtitle',
              url: track.url,
              lang: track.lang?.trim() || null,
              title: label,
            });
            onCloseMenu();
          }}
        />
      );
    default:
      return null;
  }
}
