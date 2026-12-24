import { useState, type ReactNode } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import {
  Activity,
  AudioLines,
  Loader2,
  Maximize,
  Minimize,
  Pause,
  Play,
  Ratio,
  RotateCcw,
  RotateCw,
  SkipForward,
  Subtitles,
  Volume1,
  Volume2,
  VolumeX,
} from 'lucide-react';
import type { PlaybackSessionInfo, PlayerCommand, PlayerState } from '@/types/api';
import { clamp, cn, formatSeconds } from '@/lib/utils';
import { PlayerSlider } from './PlayerSlider';
import {
  PlayerMenuContent,
  formatSpeed,
  normalizeAspect,
  type PlayerMenuKind,
} from './PlayerMenus';

const MENU_TITLES: Record<PlayerMenuKind, string> = {
  speed: 'Playback speed',
  audio: 'Audio track',
  subtitle: 'Subtitles',
  aspect: 'Aspect ratio',
};

function IconButton({
  label,
  onClick,
  disabled,
  active,
  children,
}: {
  label: string;
  onClick: () => void;
  disabled?: boolean;
  active?: boolean;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      aria-pressed={active}
      disabled={disabled}
      onClick={onClick}
      className={cn(
        'inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-full text-white/85 transition-colors hover:bg-white/10 hover:text-white disabled:cursor-not-allowed disabled:opacity-40',
        active && 'bg-white/15 text-white',
      )}
    >
      {children}
    </button>
  );
}

export function PlayerControls({
  state,
  session,
  visible,
  activeMenu,
  onToggleMenu,
  onCloseMenu,
  onCommand,
  onReplay,
  replaying,
  onNextEpisode,
  nextPending,
  onHoverChange,
  onInteraction,
  showStats,
  onToggleStats,
  skipSeconds,
}: {
  state: PlayerState;
  session: PlaybackSessionInfo;
  visible: boolean;
  activeMenu: PlayerMenuKind | null;
  onToggleMenu: (menu: PlayerMenuKind) => void;
  onCloseMenu: () => void;
  onCommand: (command: PlayerCommand) => void;
  onReplay: () => void;
  replaying: boolean;
  onNextEpisode: () => void;
  nextPending: boolean;
  onHoverChange: (hovering: boolean) => void;
  onInteraction: () => void;
  showStats: boolean;
  onToggleStats: () => void;
  skipSeconds?: number;
}) {
  const [previewSeek, setPreviewSeek] = useState<number | null>(null);
  const skip = Math.max(1, skipSeconds ?? 10);

  const duration = Math.max(0, Number.isFinite(state.durationSeconds) ? state.durationSeconds : 0);
  const position = clamp(Number.isFinite(state.positionSeconds) ? state.positionSeconds : 0, 0, duration);
  const seekMax = Math.max(1, duration);
  const seekValue = Math.min(position, seekMax);
  const volume = clamp(Number.isFinite(state.volume) ? state.volume : 0, 0, 100);

  const ended = state.status === 'ended';
  const loading = state.status === 'loading' || state.status === 'idle';
  const errored = state.status === 'error';
  const isPlaying = state.status === 'playing' && !state.paused;
  const canToggle = state.status === 'playing' || state.status === 'paused';
  const canSeek = duration > 0 && !loading && !errored;
  const volumeDisabled = loading || errored;

  const selectedAudio = state.tracks.find((track) => track.kind === 'audio' && track.selected) ?? null;
  const selectedSubtitle =
    state.tracks.find((track) => track.kind === 'subtitle' && track.selected) ?? null;

  const aspectKey = normalizeAspect(state.aspectRatio);
  const aspectLabel =
    aspectKey === 'auto'
      ? 'Auto'
      : aspectKey === 'fill'
        ? 'Fill'
        : (state.aspectRatio?.trim() ?? aspectKey);

  const VolumeIcon = state.muted || volume === 0 ? VolumeX : volume < 50 ? Volume1 : Volume2;

  const handlePlayPause = () => {
    onInteraction();
    if (ended) {
      onReplay();
      return;
    }
    if (canToggle) onCommand({ action: 'togglePause' });
  };

  const toggleMenu = (menu: PlayerMenuKind) => {
    onInteraction();
    onToggleMenu(menu);
  };

  const menuButtonClass = (active: boolean) =>
    cn(
      'relative inline-flex h-10 min-w-10 shrink-0 items-center justify-center gap-1.5 rounded-full px-2.5 text-xs font-semibold transition-colors',
      active ? 'bg-white/15 text-white' : 'text-white/85 hover:bg-white/10 hover:text-white',
    );

  const commandFromControl = (command: PlayerCommand) => {
    onInteraction();
    onCommand(command);
  };

  return (
    <motion.div
      className={cn('absolute inset-x-0 bottom-0 z-30', !visible && 'pointer-events-none')}
      initial={false}
      animate={{ opacity: visible ? 1 : 0, y: visible ? 0 : 14 }}
      transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
      onMouseEnter={() => onHoverChange(true)}
      onMouseLeave={() => onHoverChange(false)}
      onFocusCapture={() => onHoverChange(true)}
      onBlurCapture={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
          onHoverChange(false);
        }
      }}
      onPointerDown={onInteraction}
    >
      <AnimatePresence initial={false}>
        {activeMenu ? (
          <motion.div
            key={activeMenu}
            initial={{ opacity: 0, y: 8, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 6, scale: 0.98 }}
            transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
            role="menu"
            aria-label={MENU_TITLES[activeMenu]}
            data-player-menu="true"
            className="glass-panel scrollbar-thin absolute bottom-full left-4 right-4 z-40 mb-2 max-h-[min(58vh,380px)] overflow-y-auto rounded-xl p-1.5 shadow-lift sm:left-6 sm:right-auto sm:mb-3 sm:w-[360px]"
          >
            <PlayerMenuContent
              kind={activeMenu}
              state={state}
              session={session}
              onCommand={commandFromControl}
              onCloseMenu={onCloseMenu}
            />
          </motion.div>
        ) : null}
      </AnimatePresence>

      <div className="safe-bottom bg-gradient-to-t from-black via-black/80 to-transparent pb-3 pt-16 sm:pb-5 sm:pt-20">
        <div className="space-y-2 px-4 sm:space-y-2.5 sm:px-6 lg:px-8">
          {/* Seek bar */}
          <div className="flex items-center gap-3 sm:gap-4">
            <span className="w-12 shrink-0 text-right text-xs font-medium tabular-nums text-white/90 sm:w-14 sm:text-[0.8rem]">
              {formatSeconds(previewSeek ?? position)}
            </span>
            <PlayerSlider
              ariaLabel="Seek"
              className="min-w-0 flex-1"
              value={seekValue}
              min={0}
              max={seekMax}
              step={1}
              disabled={!canSeek}
              formatValue={(value) => formatSeconds(value)}
              onPreview={setPreviewSeek}
              onCommit={(value) =>
                commandFromControl({ action: 'seek', positionSeconds: Math.round(value) })
              }
            />
            <span className="w-12 shrink-0 text-xs font-medium tabular-nums text-white/65 sm:w-14 sm:text-[0.8rem]">
              {formatSeconds(duration)}
            </span>
          </div>

          {/* Buttons */}
          <div className="flex flex-wrap items-center gap-x-1 gap-y-1.5 sm:gap-x-1.5">
            <div className="flex items-center gap-0.5 sm:gap-1">
              <button
                type="button"
                onClick={handlePlayPause}
                disabled={!canToggle && !ended}
                aria-label={ended ? 'Replay' : isPlaying ? 'Pause' : 'Play'}
                title={ended ? 'Replay' : isPlaying ? 'Pause (k)' : 'Play (k)'}
                className="inline-flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-white text-ink shadow-lift transition-transform hover:scale-105 active:scale-95 disabled:cursor-not-allowed disabled:opacity-40"
              >
                {replaying ? (
                  <Loader2 className="h-5 w-5 animate-spin" aria-hidden />
                ) : isPlaying ? (
                  <Pause className="h-5 w-5 fill-current" aria-hidden />
                ) : (
                  <Play className="ml-0.5 h-5 w-5 fill-current" aria-hidden />
                )}
              </button>

              <IconButton
                label={`Back ${skip} seconds`}
                disabled={!canSeek}
                onClick={() => commandFromControl({ action: 'seekBy', deltaSeconds: -skip })}
              >
                <span className="relative inline-flex items-center justify-center">
                  <RotateCcw className="h-5 w-5" aria-hidden />
                  <span className="absolute text-[0.44rem] font-bold leading-none">{skip}</span>
                </span>
              </IconButton>
              <IconButton
                label={`Forward ${skip} seconds`}
                disabled={!canSeek}
                onClick={() => commandFromControl({ action: 'seekBy', deltaSeconds: skip })}
              >
                <span className="relative inline-flex items-center justify-center">
                  <RotateCw className="h-5 w-5" aria-hidden />
                  <span className="absolute text-[0.44rem] font-bold leading-none">{skip}</span>
                </span>
              </IconButton>

              {session.nextEpisode ? (
                <IconButton
                  label={`Next episode${session.nextEpisode.title ? `: ${session.nextEpisode.title}` : ''}`}
                  disabled={nextPending}
                  onClick={() => {
                    onInteraction();
                    onNextEpisode();
                  }}
                >
                  {nextPending ? (
                    <Loader2 className="h-[18px] w-[18px] animate-spin" aria-hidden />
                  ) : (
                    <SkipForward className="h-[18px] w-[18px]" aria-hidden />
                  )}
                </IconButton>
              ) : null}
            </div>

            <div className="hidden h-6 w-px bg-white/10 sm:block" aria-hidden="true" />

            <div className="flex items-center gap-0.5 sm:gap-1">
              <IconButton
                label={state.muted ? 'Unmute (m)' : 'Mute (m)'}
                disabled={volumeDisabled}
                onClick={() => commandFromControl({ action: 'setMute', muted: !state.muted })}
              >
                <VolumeIcon className="h-[19px] w-[19px]" aria-hidden />
              </IconButton>
              <PlayerSlider
                variant="volume"
                ariaLabel="Volume"
                className="w-16 sm:w-24"
                value={volume}
                min={0}
                max={100}
                step={1}
                disabled={volumeDisabled}
                formatValue={(value) => `${Math.round(value)}%`}
                onCommit={(value) => commandFromControl({ action: 'setVolume', volume: Math.round(value) })}
              />
            </div>

            <div className="ml-auto flex items-center gap-0.5 sm:gap-1">
              <button
                type="button"
                data-player-menu-toggle="true"
                aria-haspopup="menu"
                aria-expanded={activeMenu === 'speed'}
                aria-label={`Playback speed ${formatSpeed(state.speed)}`}
                title="Playback speed"
                onClick={() => toggleMenu('speed')}
                className={cn(menuButtonClass(activeMenu === 'speed'), 'min-w-[46px]')}
              >
                {formatSpeed(state.speed)}
              </button>

              <button
                type="button"
                data-player-menu-toggle="true"
                aria-haspopup="menu"
                aria-expanded={activeMenu === 'subtitle'}
                aria-label="Subtitles"
                title="Subtitles"
                onClick={() => toggleMenu('subtitle')}
                className={menuButtonClass(activeMenu === 'subtitle')}
              >
                <Subtitles className="h-[19px] w-[19px]" aria-hidden />
                {selectedSubtitle ? (
                  <span className="absolute right-1.5 top-1.5 h-1.5 w-1.5 rounded-full bg-brand" aria-hidden />
                ) : null}
              </button>

              <button
                type="button"
                data-player-menu-toggle="true"
                aria-haspopup="menu"
                aria-expanded={activeMenu === 'audio'}
                aria-label={selectedAudio ? `Audio track: ${selectedAudio.title ?? selectedAudio.lang ?? selectedAudio.id}` : 'Audio track'}
                title="Audio track"
                onClick={() => toggleMenu('audio')}
                className={menuButtonClass(activeMenu === 'audio')}
              >
                <AudioLines className="h-[19px] w-[19px]" aria-hidden />
              </button>

              <button
                type="button"
                data-player-menu-toggle="true"
                aria-haspopup="menu"
                aria-expanded={activeMenu === 'aspect'}
                aria-label={`Aspect ratio: ${aspectLabel}`}
                title="Aspect ratio"
                onClick={() => toggleMenu('aspect')}
                className={menuButtonClass(activeMenu === 'aspect')}
              >
                <Ratio className="h-[19px] w-[19px]" aria-hidden />
              </button>

              <IconButton
                label="Playback stats (s)"
                active={showStats}
                onClick={() => {
                  onInteraction();
                  onToggleStats();
                }}
              >
                <Activity className="h-[19px] w-[19px]" aria-hidden />
              </IconButton>

              <IconButton
                label={state.fullscreen ? 'Exit fullscreen (f)' : 'Fullscreen (f)'}
                active={state.fullscreen}
                onClick={() => commandFromControl({ action: 'setFullscreen', fullscreen: !state.fullscreen })}
              >
                {state.fullscreen ? (
                  <Minimize className="h-[19px] w-[19px]" aria-hidden />
                ) : (
                  <Maximize className="h-[19px] w-[19px]" aria-hidden />
                )}
              </IconButton>
            </div>
          </div>
        </div>
      </div>
    </motion.div>
  );
}
