import { useCallback, useEffect, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { ArrowLeft, Loader2 } from 'lucide-react';
import { errorMessage } from '@/lib/api';
import { clamp, cn } from '@/lib/utils';
import { applyAppearance, useSettings } from '@/hooks/useSettings';
import {
  useNextEpisode,
  usePlayerCommand,
  usePlayerState,
  useStopPlayback,
} from '@/hooks/usePlayer';
import { Button } from '@/components/ui/Button';
import { ErrorState, InlineNotice } from '@/components/ui/States';
import { Toaster } from '@/components/ui/Toaster';
import { episodeLabel } from '@/components/details/episodeUtils';
import { PlayerTopBar } from '@/components/player/PlayerTopBar';
import { PlayerControls } from '@/components/player/PlayerControls';
import { PlayerStatsPanel } from '@/components/player/PlayerStatsPanel';
import { PlayerTorrentHud } from '@/components/player/PlayerTorrentHud';
import type { PlayerMenuKind } from '@/components/player/PlayerMenus';
import {
  EngineMissingPanel,
  PlayerEmptyState,
  PlayerEndedOverlay,
  PlayerErrorOverlay,
  PlayerLoadingOverlay,
} from '@/components/player/PlayerStates';
import type { PlaybackSessionInfo, PlayerState } from '@/types/api';

const CONTROLS_HIDE_MS = 3000;
const SHELL_CLASS =
  'fixed inset-0 z-[60] select-none overflow-hidden bg-black font-sans text-white';

export default function MpvPlayerPage() {
  const navigate = useNavigate();

  // PlayerPage renders outside AppShell, so it applies appearance itself.
  const { data: settings } = useSettings();
  const skipSeconds = Math.max(1, settings?.playback.skipSeconds ?? 10);
  const skipLongSeconds = Math.max(1, settings?.playback.skipLongSeconds ?? 30);
  useEffect(() => {
    if (settings) applyAppearance(settings);
  }, [settings]);

  useEffect(() => {
    const previous = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    return () => {
      document.body.style.overflow = previous;
    };
  }, []);

  const playerQuery = usePlayerState();
  const state = playerQuery.data;
  const { mutate: sendCommand, mutateAsync: sendCommandAsync } = usePlayerCommand();
  const stopPlayback = useStopPlayback();

  const session = state?.session ?? null;
  const status = state?.status ?? 'idle';
  const { next, goNext, pending: nextPending } = useNextEpisode(session);

  const [activeMenu, setActiveMenu] = useState<PlayerMenuKind | null>(null);
  const [showStats, setShowStats] = useState(false);
  const [controlsVisible, setControlsVisible] = useState(true);
  const [hoveringControls, setHoveringControls] = useState(false);
  const [replaying, setReplaying] = useState(false);

  const stateRef = useRef<PlayerState | undefined>(state);
  stateRef.current = state;
  const menuRef = useRef<PlayerMenuKind | null>(activeMenu);
  menuRef.current = activeMenu;

  const hideTimerRef = useRef<number | null>(null);
  const hoveringRef = useRef(false);
  const menuOpenRef = useRef(false);
  const playingRef = useRef(false);
  const replayingRef = useRef(false);
  const lastWakeRef = useRef(0);
  const lastMenuDismissRef = useRef(0);

  const pausedNow = state ? state.status === 'paused' || state.paused : false;
  const isActivelyPlaying = Boolean(
    state && state.engineAvailable && state.session && state.status === 'playing' && !pausedNow,
  );

  const clearHideTimer = useCallback(() => {
    if (hideTimerRef.current !== null) {
      window.clearTimeout(hideTimerRef.current);
      hideTimerRef.current = null;
    }
  }, []);

  const scheduleHide = useCallback(() => {
    clearHideTimer();
    if (!playingRef.current || hoveringRef.current || menuOpenRef.current) return;
    hideTimerRef.current = window.setTimeout(() => {
      hideTimerRef.current = null;
      if (playingRef.current && !hoveringRef.current && !menuOpenRef.current) {
        setControlsVisible(false);
      }
    }, CONTROLS_HIDE_MS);
  }, [clearHideTimer]);

  const wake = useCallback(() => {
    lastWakeRef.current = Date.now();
    setControlsVisible(true);
    scheduleHide();
  }, [scheduleHide]);

  // Keep the chrome visible unless a video is actively playing untouched.
  useEffect(() => {
    hoveringRef.current = hoveringControls;
    menuOpenRef.current = activeMenu !== null;
    playingRef.current = isActivelyPlaying;
    if (!isActivelyPlaying || activeMenu !== null || hoveringControls) {
      clearHideTimer();
      setControlsVisible(true);
      return;
    }
    scheduleHide();
    return clearHideTimer;
  }, [isActivelyPlaying, activeMenu, hoveringControls, clearHideTimer, scheduleHide]);

  useEffect(() => () => clearHideTimer(), [clearHideTimer]);

  // Any pointer movement or touch wakes the controls and restarts the hide timer.
  useEffect(() => {
    const onMouseMove = () => {
      const now = Date.now();
      if (now - lastWakeRef.current < 120) return;
      wake();
    };
    const onTouchStart = () => wake();
    window.addEventListener('mousemove', onMouseMove, { passive: true });
    window.addEventListener('touchstart', onTouchStart, { passive: true });
    return () => {
      window.removeEventListener('mousemove', onMouseMove);
      window.removeEventListener('touchstart', onTouchStart);
    };
  }, [wake]);

  // Close open menus when playback ends/errors or the session changes.
  useEffect(() => {
    if (status === 'ended' || status === 'error' || status === 'idle') {
      setActiveMenu(null);
    }
  }, [status]);

  const sessionId = session?.sessionId ?? null;
  useEffect(() => {
    setActiveMenu(null);
  }, [sessionId]);

  // Outside-click dismissal for the popover menus.
  useEffect(() => {
    if (activeMenu === null) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as Element | null;
      if (!target) return;
      if (target.closest('[data-player-menu="true"]')) return;
      if (target.closest('[data-player-menu-toggle="true"]')) return;
      lastMenuDismissRef.current = Date.now();
      setActiveMenu(null);
    };
    document.addEventListener('pointerdown', onPointerDown, true);
    return () => document.removeEventListener('pointerdown', onPointerDown, true);
  }, [activeMenu]);

  const replay = useCallback(() => {
    if (replayingRef.current) return;
    replayingRef.current = true;
    setReplaying(true);
    void (async () => {
      try {
        await sendCommandAsync({ action: 'seek', positionSeconds: 0 });
        await sendCommandAsync({ action: 'play' });
      } catch {
        /* the mutation hook already surfaced the failure as a toast */
      } finally {
        replayingRef.current = false;
        setReplaying(false);
      }
    })();
  }, [sendCommandAsync]);

  // Back: fire-and-forget stop, never block navigation on it.
  const leavePlayer = useCallback(() => {
    stopPlayback();
    navigate(-1);
  }, [navigate, stopPlayback]);

  const handleOpenDetails = useCallback(() => {
    stopPlayback();
  }, [stopPlayback]);

  const openPlaybackSettings = useCallback(() => {
    if (stateRef.current?.session) stopPlayback();
    navigate('/settings?section=playback');
  }, [navigate, stopPlayback]);

  const tryDifferentSource = useCallback(() => {
    const current = stateRef.current?.session;
    if (!current) {
      navigate('/discover');
      return;
    }
    stopPlayback();
    const params = new URLSearchParams();
    if (current.episodeId) params.set('episode', current.episodeId);
    const query = params.toString();
    navigate(
      `/details/${encodeURIComponent(current.mediaType)}/${encodeURIComponent(current.mediaId)}${query ? `?${query}` : ''}`,
    );
  }, [navigate, stopPlayback]);

  const handleToggleMenu = useCallback((menu: PlayerMenuKind) => {
    setActiveMenu((current) => (current === menu ? null : menu));
  }, []);

  const handleCloseMenu = useCallback(() => {
    setActiveMenu(null);
  }, []);

  const handleStageClick = () => {
    const current = stateRef.current;
    if (!current || !current.session || !current.engineAvailable) return;
    if (Date.now() - lastMenuDismissRef.current < 300) {
      wake();
      return;
    }
    if (!controlsVisible) {
      wake();
      return;
    }
    if (current.status === 'ended') {
      wake();
      replay();
      return;
    }
    if (current.status === 'playing' || current.status === 'paused') {
      sendCommand({ action: 'togglePause' });
    }
    wake();
  };

  // Global playback shortcuts.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      const tag = target?.tagName?.toLowerCase() ?? '';
      if (
        tag === 'input' ||
        tag === 'select' ||
        tag === 'textarea' ||
        target?.isContentEditable === true
      ) {
        return;
      }
      if (event.ctrlKey || event.metaKey || event.altKey) return;

      const key = event.key;

      if (key === 'Escape') {
        if (menuRef.current !== null) {
          event.preventDefault();
          setActiveMenu(null);
          wake();
          return;
        }
        event.preventDefault();
        leavePlayer();
        return;
      }

      wake();

      const current = stateRef.current;
      if (!current || !current.engineAvailable || !current.session) return;

      const currentStatus = current.status;
      const active = currentStatus === 'playing' || currentStatus === 'paused';

      if (key === ' ' || key === 'Spacebar' || key === 'k' || key === 'K') {
        // Let a focused button/link handle Space natively (avoids double toggles).
        if ((key === ' ' || key === 'Spacebar') && (tag === 'button' || tag === 'a')) return;
        event.preventDefault();
        if (event.repeat) return;
        if (currentStatus === 'ended') replay();
        else if (active) sendCommand({ action: 'togglePause' });
        return;
      }

      if (key === 'ArrowLeft' || key === 'ArrowRight') {
        if (!active) return;
        event.preventDefault();
        const step = event.shiftKey ? skipLongSeconds : skipSeconds;
        sendCommand({ action: 'seekBy', deltaSeconds: key === 'ArrowLeft' ? -step : step });
        return;
      }

      if (key === 'ArrowUp' || key === 'ArrowDown') {
        if (!active) return;
        event.preventDefault();
        const delta = key === 'ArrowUp' ? 5 : -5;
        sendCommand({
          action: 'setVolume',
          volume: clamp(Math.round(current.volume + delta), 0, 100),
        });
        return;
      }

      if (key === 'm' || key === 'M') {
        if (event.repeat) return;
        sendCommand({ action: 'setMute', muted: !current.muted });
        return;
      }

      if (key === 'f' || key === 'F') {
        if (event.repeat) return;
        sendCommand({ action: 'setFullscreen', fullscreen: !current.fullscreen });
        return;
      }

      if (key === 's' || key === 'S') {
        if (event.repeat) return;
        setShowStats((value) => !value);
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [sendCommand, wake, leavePlayer, replay, skipSeconds, skipLongSeconds]);

  if (playerQuery.isPending) {
    return (
      <div className="fixed inset-0 z-[60] flex items-center justify-center bg-black font-sans text-white">
        <div className="flex flex-col items-center gap-4" role="status">
          <div className="relative flex h-14 w-14 items-center justify-center">
            <span className="absolute inset-0 rounded-full border-2 border-white/10" aria-hidden />
            <Loader2 className="h-6 w-6 animate-spin text-brand" aria-hidden />
          </div>
          <p className="text-sm text-copy-secondary">Connecting to the player…</p>
        </div>
        <Toaster />
      </div>
    );
  }

  if (!state) {
    return (
      <div className="fixed inset-0 z-[60] flex items-center justify-center overflow-y-auto bg-black px-4 py-10 font-sans text-white">
        <div className="w-full max-w-lg">
          <ErrorState
            title="Player is unreachable"
            message={errorMessage(playerQuery.error)}
            onRetry={() => void playerQuery.refetch()}
          />
          <div className="mt-4 flex justify-center">
            <Button
              variant="secondary"
              icon={<ArrowLeft className="h-4 w-4" aria-hidden />}
              onClick={leavePlayer}
            >
              Back
            </Button>
          </div>
        </div>
        <Toaster />
      </div>
    );
  }

  if (!state.engineAvailable) {
    return (
      <div className={SHELL_CLASS}>
        <EngineMissingPanel
          state={state}
          session={state.session}
          onOpenSettings={openPlaybackSettings}
          onBack={leavePlayer}
        />
        <Toaster />
      </div>
    );
  }

  if (!state.session) {
    if (state.status === 'error') {
      return (
        <div className={SHELL_CLASS}>
          <div className="absolute inset-0 z-20 flex items-center justify-center overflow-y-auto px-4 py-10">
            <div className="w-full max-w-md">
              <ErrorState
                title="Playback failed"
                message={state.error ?? 'The playback engine reported an error.'}
              />
              <div className="mt-4 flex flex-wrap justify-center gap-2.5">
                <Button variant="primary" onClick={() => navigate('/discover')}>
                  Browse Discover
                </Button>
                <Button
                  variant="secondary"
                  icon={<ArrowLeft className="h-4 w-4" aria-hidden />}
                  onClick={leavePlayer}
                >
                  Back
                </Button>
              </div>
            </div>
          </div>
          <Toaster />
        </div>
      );
    }
    const loading = state.status === 'loading';
    const engineLabel =
      `${state.engineName}${state.engineVersion ? ` ${state.engineVersion}` : ''}`.trim() || null;
    return (
      <div className={SHELL_CLASS}>
        <PlayerEmptyState
          engineLabel={loading ? null : engineLabel}
          loading={loading}
          onBrowse={() => navigate('/discover')}
          onHome={() => navigate('/')}
          onBack={leavePlayer}
        />
        <Toaster />
      </div>
    );
  }

  const activeSession: PlaybackSessionInfo = state.session;
  const episodeText = episodeLabel(
    activeSession.season,
    activeSession.episode,
    activeSession.episodeTitle,
  );
  const isTorrentSession =
    activeSession.sourceType === 'torrent' || activeSession.sourceType === 'magnet';
  const backdropSrc = activeSession.background ?? activeSession.poster;
  const cursorHidden = !controlsVisible && isActivelyPlaying;

  return (
    <div className={cn(SHELL_CLASS, cursorHidden && 'cursor-none')}>
      {/* Ambient backdrop: dimmed, blurred session artwork */}
      <div className="pointer-events-none absolute inset-0" aria-hidden="true">
        {backdropSrc ? (
          <img
            src={backdropSrc}
            alt=""
            draggable={false}
            className="h-full w-full scale-110 object-cover opacity-[0.18] blur-2xl"
          />
        ) : null}
        <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_center,rgba(8,8,8,0.35)_0%,rgba(8,8,8,0.82)_70%,#000_100%)]" />
        <div className="absolute inset-0 bg-gradient-to-b from-black/65 via-transparent to-black/85" />
        <div className="grain absolute inset-0 opacity-50" />
      </div>

      {/* Stage click target: first click reveals chrome, next toggles play/pause */}
      <div className="absolute inset-0 z-10" role="presentation" onClick={handleStageClick} />

      {state.status === 'loading' ? (
        <PlayerLoadingOverlay providerName={activeSession.providerName} />
      ) : null}

      {state.status === 'error' ? (
        <PlayerErrorOverlay
          message={state.error ?? 'The playback engine reported an error.'}
          onBack={leavePlayer}
          onTryAnother={tryDifferentSource}
        />
      ) : null}

      {state.status === 'ended' ? (
        <PlayerEndedOverlay
          title={activeSession.title}
          episodeText={episodeText}
          next={next}
          replaying={replaying}
          nextPending={nextPending}
          onReplay={replay}
          onNext={() => {
            void goNext();
          }}
        />
      ) : null}

      {isTorrentSession ? <PlayerTorrentHud session={activeSession} visible={controlsVisible} /> : null}
      {showStats ? <PlayerStatsPanel state={state} /> : null}

      <PlayerTopBar
        state={state}
        session={activeSession}
        visible={controlsVisible}
        onBack={leavePlayer}
        onOpenDetails={handleOpenDetails}
        showStats={showStats}
        onToggleStats={() => setShowStats((value) => !value)}
        onToggleFullscreen={() =>
          sendCommand({ action: 'setFullscreen', fullscreen: !state.fullscreen })
        }
        onHoverChange={setHoveringControls}
        onInteraction={wake}
      />

      <PlayerControls
        state={state}
        session={activeSession}
        visible={controlsVisible}
        activeMenu={activeMenu}
        onToggleMenu={handleToggleMenu}
        onCloseMenu={handleCloseMenu}
        onCommand={sendCommand}
        onReplay={replay}
        replaying={replaying}
        onNextEpisode={() => {
          void goNext();
        }}
        nextPending={nextPending}
        onHoverChange={setHoveringControls}
        onInteraction={wake}
        showStats={showStats}
        onToggleStats={() => setShowStats((value) => !value)}
        skipSeconds={skipSeconds}
      />

      {playerQuery.isError ? (
        <div className="pointer-events-none absolute left-1/2 top-3 z-40 -translate-x-1/2">
          <InlineNotice
            tone="warning"
            className="pointer-events-auto rounded-full px-3.5 py-1.5 text-xs shadow-lift"
          >
            Connection to the player dropped — retrying…
          </InlineNotice>
        </div>
      ) : null}

      <Toaster />
    </div>
  );
}
