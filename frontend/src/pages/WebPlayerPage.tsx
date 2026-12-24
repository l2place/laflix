import { useCallback, useEffect, useMemo, useRef, useState, type MouseEvent as ReactMouseEvent } from 'react';
import { useNavigate } from 'react-router-dom';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import Hls from 'hls.js';
import {
  Activity,
  ArrowLeft,
  AudioLines,
  Check,
  Gauge,
  Loader2,
  Maximize,
  Minimize,
  Pause,
  Play,
  RotateCcw,
  RotateCw,
  SkipForward,
  Subtitles,
  Volume2,
  VolumeX,
} from 'lucide-react';
import { api, errorMessage } from '@/lib/api';
import { clamp, cn, formatBytes, formatSeconds } from '@/lib/utils';
import { applyAppearance, useSettings } from '@/hooks/useSettings';
import { WEBPLAYER_KEY } from '@/hooks/usePlayer';
import { toast } from '@/stores/uiStore';
import { Toaster } from '@/components/ui/Toaster';
import { Button } from '@/components/ui/Button';
import { activeCue, parseVtt, type VttCue } from '@/components/player/vtt';
import type { SubtitleTrack, WebAudioTrack, WebPlayerSession } from '@/types/api';

const CONTROLS_HIDE_MS = 3000;
// Chromium/WebView2 HTMLMediaElement.playbackRate throws above 16; faster
// presets are produced by FFmpeg as a time-compressed HLS stream instead.
const NATIVE_MAX_SPEED = 16;
const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 3, 4, 8, 12, 16, 25, 50];
const SHELL_CLASS = 'fixed inset-0 z-[60] select-none overflow-hidden bg-black font-sans text-white';

type MenuKind = 'speed' | 'subtitles' | 'audio' | null;

function formatSpeed(speed: number): string {
  return `${Number.isInteger(speed) ? speed : speed.toString().replace(/0+$/, '').replace(/\.$/, '')}x`;
}

function isTypingTarget(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el) return false;
  const tag = el.tagName?.toLowerCase();
  return tag === 'input' || tag === 'textarea' || tag === 'select' || el.isContentEditable === true;
}

function trackLabel(track: WebAudioTrack, index: number): string {
  if (track.title) return track.title;
  if (track.language) return track.language.toUpperCase();
  return `Track ${index + 1}`;
}

function trackMeta(track: WebAudioTrack): string {
  const parts: string[] = [];
  if (track.language && !track.title?.toLowerCase().includes(track.language.toLowerCase())) {
    parts.push(track.language.toUpperCase());
  }
  if (track.codec) parts.push(track.codec.toUpperCase());
  if (track.channels) parts.push(`${track.channels}ch`);
  return parts.join(' · ');
}

/**
 * Embedded in-window player. Drives an HTML `<video>` element: direct MP4/WebM
 * URLs play natively, everything else is a local FFmpeg-backed HLS stream
 * served by the Rust API. Features: play/pause, ±10s (Shift ±30s), seek bar,
 * volume/mute, playback speed, audio track (dub) switching, subtitles overlay
 * (external add-on tracks converted to WebVTT), resume + progress persistence,
 * watch history, episode chaining, torrent stats (seeders/peers/speed/%) and a
 * diagnostics panel.
 */
export default function WebPlayerPage({ session }: { session: WebPlayerSession }) {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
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

  const videoRef = useRef<HTMLVideoElement>(null);
  const shellRef = useRef<HTMLDivElement>(null);
  const hlsRef = useRef<Hls | null>(null);

  const [playing, setPlaying] = useState(false);
  const [buffering, setBuffering] = useState(true);
  const [ended, setEnded] = useState(false);
  const [currentAbs, setCurrentAbs] = useState(session.startOffsetSeconds || 0);
  const [mediaDuration, setMediaDuration] = useState(session.durationSeconds || 0);
  const [volume, setVolume] = useState(1);
  const [muted, setMuted] = useState(false);
  const [speed, setSpeed] = useState(1);
  const [activeMenu, setActiveMenu] = useState<MenuKind>(null);
  const [showStats, setShowStats] = useState(false);
  const [controlsVisible, setControlsVisible] = useState(true);
  const [seekPreview, setSeekPreview] = useState<number | null>(null);
  const [seekHover, setSeekHover] = useState<{ pct: number; time: number } | null>(null);
  const [switching, setSwitching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [fullscreen, setFullscreen] = useState(false);
  const [subtitleTick, setSubtitleTick] = useState(0);
  const [selectedSubtitleId, setSelectedSubtitleId] = useState<string | null>(null);
  const [selectedSubtitleLabel, setSelectedSubtitleLabel] = useState<string | null>(null);
  const [cues, setCues] = useState<VttCue[]>([]);
  const [subtitleLoading, setSubtitleLoading] = useState(false);
  const [subtitleOffset, setSubtitleOffset] = useState(0);
  const [subtitleSyncState, setSubtitleSyncState] = useState<
    'idle' | 'analyzing' | 'synced' | 'unmatched' | 'error'
  >('idle');
  const [subtitleSyncInfo, setSubtitleSyncInfo] = useState<{ confidence: number; margin: number } | null>(null);

  const sessionRef = useRef(session);
  sessionRef.current = session;
  const stateRef = useRef({ playing, muted, volume, speed, ended });
  stateRef.current = { playing, muted, volume, speed, ended };
  const menuRef = useRef<MenuKind>(activeMenu);
  menuRef.current = activeMenu;
  const controlsVisibleRef = useRef(controlsVisible);
  controlsVisibleRef.current = controlsVisible;

  const resumeOnReadyRef = useRef(true);
  const attachKeyRef = useRef('');
  const historySentRef = useRef(false);
  const stoppedRef = useRef(false);
  const lastSaveRef = useRef(Date.now());
  const lastUiTickRef = useRef(0);
  const autoSubtitleTriedRef = useRef<string | null>(null);
  const hideTimerRef = useRef<number | null>(null);
  const hoverControlsRef = useRef(false);
  const subtitleSyncSeqRef = useRef(0);

  // Reset per-session bookkeeping.
  useEffect(() => {
    historySentRef.current = false;
    stoppedRef.current = false;
    lastSaveRef.current = Date.now();
    resumeOnReadyRef.current = true;
    attachKeyRef.current = '';
    autoSubtitleTriedRef.current = null;
    setEnded(false);
    setError(null);
    setSwitching(false);
    setBuffering(true);
    setSpeed(session.streamSpeed && session.streamSpeed > 1 ? session.streamSpeed : 1);
    subtitleSyncSeqRef.current += 1;
    setSubtitleOffset(0);
    setSubtitleSyncState('idle');
    setSubtitleSyncInfo(null);
    setCues([]);
    setSelectedSubtitleId(null);
    setSelectedSubtitleLabel(null);
    setCurrentAbs(session.startOffsetSeconds || 0);
    setMediaDuration(session.durationSeconds || 0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [session.sessionId]);

  // Keep refs onto the latest helpers for event handlers / cleanup.
  const absoluteTime = useCallback((): number => {
    const v = videoRef.current;
    const ss = sessionRef.current;
    if (!v) return ss.startOffsetSeconds || 0;
    if (ss.mode === 'direct') return v.currentTime || 0;
    // Turbo epochs bake the speed multiplier into the stream timeline.
    return (ss.startOffsetSeconds || 0) + (v.currentTime || 0) * (ss.streamSpeed || 1);
  }, []);

  const totalDuration = useCallback((): number => {
    const v = videoRef.current;
    const ss = sessionRef.current;
    if (ss.durationSeconds > 0) return ss.durationSeconds;
    if (ss.mode === 'direct') return v && Number.isFinite(v.duration) ? v.duration : 0;
    return (
      (ss.startOffsetSeconds || 0) +
      (v && Number.isFinite(v.duration) ? v.duration : 0) * (ss.streamSpeed || 1)
    );
  }, []);

  const persistProgress = useCallback(
    async (completed: boolean) => {
      const ss = sessionRef.current;
      const pos = absoluteTime();
      const dur = totalDuration();
      if (pos < 1 && !completed) return;
      try {
        await api.library.saveProgress({
          mediaId: ss.mediaId,
          type: ss.mediaType,
          title: ss.title,
          poster: ss.poster,
          year: null,
          addonId: null,
          episodeId: ss.episodeId,
          season: ss.season,
          episode: ss.episode,
          episodeTitle: ss.episodeTitle,
          positionSeconds: Math.max(0, pos),
          durationSeconds: Math.max(0, dur),
          completed,
        });
      } catch {
        /* progress saves are best-effort */
      }
    },
    [absoluteTime, totalDuration],
  );

  const sendHistoryOnce = useCallback(
    async (completed: boolean) => {
      if (historySentRef.current) return;
      const pos = absoluteTime();
      if (pos < 1 && !completed) return;
      historySentRef.current = true;
      const ss = sessionRef.current;
      try {
        await api.library.addHistory({
          mediaId: ss.mediaId,
          type: ss.mediaType,
          title: ss.title,
          poster: ss.poster,
          episodeId: ss.episodeId,
          season: ss.season,
          episode: ss.episode,
          episodeTitle: ss.episodeTitle,
          durationSeconds: totalDuration() || null,
          completed,
        });
      } catch {
        historySentRef.current = false;
      }
    },
    [absoluteTime, totalDuration],
  );
  const persistRef = useRef({ persistProgress, sendHistoryOnce });
  persistRef.current = { persistProgress, sendHistoryOnce };

  const invalidateLibraryQueries = useCallback(() => {
    for (const key of ['home', 'library', 'progress', 'history', 'collections', 'meta']) {
      void queryClient.invalidateQueries({ queryKey: [key] });
    }
  }, [queryClient]);

  // ------------------------------------------------------------------ streams

  // Direct (native <video>) playback.
  useEffect(() => {
    const v = videoRef.current;
    if (!v || session.mode !== 'direct') return;
    const key = `direct:${session.sessionId}`;
    if (attachKeyRef.current === key) return;
    attachKeyRef.current = key;
    hlsRef.current?.destroy();
    hlsRef.current = null;
    setError(null);
    setEnded(false);
    setBuffering(true);
    setSwitching(false);
    v.src = session.streamUrl;
    v.load();
    const start = session.startOffsetSeconds || 0;
    const onMeta = () => {
      if (Number.isFinite(v.duration) && v.duration > 0) setMediaDuration(v.duration);
      if (start > 0) {
        try {
          v.currentTime = start;
        } catch {
          /* ignore */
        }
      }
      setCurrentAbs(start);
    };
    v.addEventListener('loadedmetadata', onMeta, { once: true });
    v.playbackRate = Math.min(stateRef.current.speed, NATIVE_MAX_SPEED);
    v.volume = stateRef.current.volume;
    v.muted = stateRef.current.muted;
    if (resumeOnReadyRef.current) void v.play().catch(() => setBuffering(false));
    return () => {
      v.removeEventListener('loadedmetadata', onMeta);
    };
  }, [session.sessionId, session.mode, session.streamUrl, session.startOffsetSeconds]);

  // HLS (FFmpeg-backed local playlist) playback, attached once the playlist has
  // at least one segment. Re-attaches whenever the backend restarts FFmpeg at a
  // new position or audio track (new epoch → new streamUrl).
  useEffect(() => {
    if (session.mode !== 'hls') return;
    if (session.status === 'preparing') {
      setBuffering(true);
      return;
    }
    if (session.status === 'error') {
      setSwitching(false);
      setBuffering(false);
      if (session.error) setError(session.error);
      return;
    }
    const v = videoRef.current;
    if (!v) return;
    const key = `${session.sessionId}:${session.epoch}`;
    if (attachKeyRef.current === key) return;
    attachKeyRef.current = key;

    let cancelled = false;
    void (async () => {
      try {
        const { url, token } = await api.webplayer.hlsSource(session.streamUrl);
        if (cancelled || !videoRef.current) return;
        const video = videoRef.current;
        hlsRef.current?.destroy();
        hlsRef.current = null;
        setError(null);
        setEnded(false);
        setBuffering(true);
        // A turbo stream already advances at `streamSpeed`; keep the element at 1x
        // so the multiplier is not applied twice. Normal epochs play the user's
        // chosen native rate (<= 16x).
        video.playbackRate =
          (session.streamSpeed ?? 1) > 1 ? 1 : Math.min(stateRef.current.speed, NATIVE_MAX_SPEED);
        video.volume = stateRef.current.volume;
        video.muted = stateRef.current.muted;
        const shouldResume = resumeOnReadyRef.current;
        setCurrentAbs(session.startOffsetSeconds);

        if (Hls.isSupported()) {
          const hls = new Hls({
            startPosition: 0,
            enableWorker: true,
            backBufferLength: 60,
            maxBufferLength: 30,
            xhrSetup: (xhr) => {
              xhr.setRequestHeader('Authorization', `Bearer ${token}`);
            },
          });
          hlsRef.current = hls;
          hls.on(Hls.Events.MANIFEST_PARSED, () => {
            try {
              video.currentTime = 0;
            } catch {
              /* ignore */
            }
            setSwitching(false);
            if (shouldResume) void video.play().catch(() => setBuffering(false));
          });
          hls.on(Hls.Events.ERROR, (_event, data) => {
            if (!data.fatal) return;
            if (data.type === Hls.ErrorTypes.NETWORK_ERROR) {
              try {
                hls.startLoad();
              } catch {
                setError('The stream could not be loaded (network error).');
              }
            } else if (data.type === Hls.ErrorTypes.MEDIA_ERROR) {
              try {
                hls.recoverMediaError();
              } catch {
                setError('The video stream could not be decoded.');
              }
            } else {
              setError('Playback stream error.');
            }
          });
          hls.loadSource(url);
          hls.attachMedia(video);
        } else if (video.canPlayType('application/vnd.apple.mpegurl')) {
          video.src = url;
          video.addEventListener(
            'loadedmetadata',
            () => {
              setSwitching(false);
              if (shouldResume) void video.play().catch(() => setBuffering(false));
            },
            { once: true },
          );
        } else {
          setError('HLS playback is not supported in this webview.');
        }
      } catch (err) {
        if (!cancelled) {
          setError(errorMessage(err));
          setSwitching(false);
          setBuffering(false);
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [session.mode, session.status, session.streamUrl, session.epoch, session.sessionId, session.startOffsetSeconds, session.streamSpeed, session.error]);

  // -------------------------------------------------------------- navigation

  const stopAndLeave = useCallback(
    async (destination?: string) => {
      if (stoppedRef.current) return;
      stoppedRef.current = true;
      const ss = sessionRef.current;
      await Promise.allSettled([
        persistRef.current.persistProgress(stateRef.current.ended),
        persistRef.current.sendHistoryOnce(stateRef.current.ended),
      ]);
      queryClient.setQueryData(WEBPLAYER_KEY, null);
      try {
        await api.webplayer.command({ action: 'stop' });
      } catch {
        /* ignore */
      }
      invalidateLibraryQueries();
      if (destination) navigate(destination);
      else if (window.history.length > 1) navigate(-1);
      else navigate(`/details/${encodeURIComponent(ss.mediaType)}/${encodeURIComponent(ss.mediaId)}`);
    },
    [invalidateLibraryQueries, navigate, queryClient],
  );
  const stopAndLeaveRef = useRef(stopAndLeave);
  stopAndLeaveRef.current = stopAndLeave;

  // Final save + backend teardown when leaving the route by other means
  // (browser back, in-app navigation). Deferred briefly so a quick
  // unmount/remount (e.g. dev hot reload) never tears down an active stream.
  const pendingLeaveRef = useRef<number | null>(null);
  useEffect(() => {
    if (pendingLeaveRef.current !== null) {
      window.clearTimeout(pendingLeaveRef.current);
      pendingLeaveRef.current = null;
    }
    return () => {
      if (pendingLeaveRef.current !== null) window.clearTimeout(pendingLeaveRef.current);
      pendingLeaveRef.current = window.setTimeout(() => {
        pendingLeaveRef.current = null;
        const ss = sessionRef.current;
        const leaveId = ss.sessionId;
        const v = videoRef.current;
        const endedNow = stateRef.current.ended;
        const pos = v
          ? ss.mode === 'direct'
            ? v.currentTime || 0
            : (ss.startOffsetSeconds || 0) + (v.currentTime || 0) * (ss.streamSpeed || 1)
          : 0;
        const dur =
          ss.durationSeconds > 0
            ? ss.durationSeconds
            : ss.mode === 'direct' && v && Number.isFinite(v.duration)
              ? v.duration
              : 0;
        const needsHistory = !historySentRef.current;
        hlsRef.current?.destroy();
        hlsRef.current = null;
        if (v) {
          v.pause();
          v.removeAttribute('src');
          try {
            v.load();
          } catch {
            /* ignore */
          }
        }
        if (stoppedRef.current) return;
        void (async () => {
          // Only tear down when this page's session is still the active one.
          // A newer session (or an explicit stop) must never be touched here.
          let active: WebPlayerSession | null = null;
          try {
            active = await api.webplayer.state();
          } catch {
            return;
          }
          if (!active || active.sessionId !== leaveId) return;
          stoppedRef.current = true;
          if (pos >= 1 || endedNow) {
            await api.library
              .saveProgress({
                mediaId: ss.mediaId,
                type: ss.mediaType,
                title: ss.title,
                poster: ss.poster,
                year: null,
                addonId: null,
                episodeId: ss.episodeId,
                season: ss.season,
                episode: ss.episode,
                episodeTitle: ss.episodeTitle,
                positionSeconds: Math.max(0, pos),
                durationSeconds: Math.max(0, dur),
                completed: endedNow,
              })
              .catch(() => undefined);
          }
          if (needsHistory && (pos >= 1 || endedNow)) {
            await api.library
              .addHistory({
                mediaId: ss.mediaId,
                type: ss.mediaType,
                title: ss.title,
                poster: ss.poster,
                episodeId: ss.episodeId,
                season: ss.season,
                episode: ss.episode,
                episodeTitle: ss.episodeTitle,
                durationSeconds: dur || null,
                completed: endedNow,
              })
              .catch(() => undefined);
          }
          try {
            await api.webplayer.command({ action: 'stop' });
          } catch {
            /* ignore */
          }
          for (const key of ['home', 'library', 'progress', 'history']) {
            void queryClient.invalidateQueries({ queryKey: [key] });
          }
        })();
      }, 150);
    };
  }, [queryClient]);

  // Periodic progress persistence while playing.
  useEffect(() => {
    const id = window.setInterval(() => {
      if (stoppedRef.current || !stateRef.current.playing) return;
      lastSaveRef.current = Date.now();
      void persistRef.current.persistProgress(false);
    }, 5000);
    return () => window.clearInterval(id);
  }, []);

  // ---------------------------------------------------------------- controls

  const seekTo = useCallback(
    async (targetAbs: number, autoplay = true) => {
      const v = videoRef.current;
      if (!v) return;
      const ss = sessionRef.current;
      const total = totalDuration();
      const upper = total > 0 ? Math.max(0, total - 0.1) : targetAbs;
      const target = clamp(targetAbs, 0, upper);
      setEnded(false);
      if (ss.mode === 'direct') {
        try {
          v.currentTime = target;
        } catch {
          /* ignore */
        }
        setCurrentAbs(target);
        if (autoplay) void v.play().catch(() => undefined);
        return;
      }
      const streamSpeed = ss.streamSpeed || 1;
      // The element timeline runs at `streamSpeed` for turbo epochs; map the
      // source-time target onto it before deciding whether a restart is needed.
      const local = (target - (ss.startOffsetSeconds || 0)) / streamSpeed;
      const localDur = Number.isFinite(v.duration) ? v.duration : 0;
      if (localDur > 0 && local >= 0 && local <= localDur) {
        try {
          v.currentTime = Math.min(local, Math.max(0, localDur - 0.1));
        } catch {
          /* ignore */
        }
        setCurrentAbs(target);
        if (autoplay) void v.play().catch(() => undefined);
        return;
      }
      // Outside the current playlist window → restart FFmpeg at the target.
      resumeOnReadyRef.current = autoplay;
      attachKeyRef.current = '';
      setSwitching(true);
      setBuffering(true);
      setError(null);
      try {
        const next = await api.webplayer.command({ action: 'seek', positionSeconds: target });
        if (next) {
          queryClient.setQueryData(WEBPLAYER_KEY, next);
          setCurrentAbs(next.startOffsetSeconds);
        }
      } catch (err) {
        setSwitching(false);
        setBuffering(false);
        const message = errorMessage(err);
        setError(message);
        toast(message, 'error');
      }
    },
    [queryClient, totalDuration],
  );

  const togglePlay = useCallback(() => {
    const v = videoRef.current;
    if (!v) return;
    if (stateRef.current.ended) {
      void seekTo(sessionRef.current.mode === 'direct' ? 0 : 0, true);
      return;
    }
    if (v.paused) {
      void v.play().catch(() => undefined);
    } else {
      v.pause();
    }
  }, [seekTo]);

  const seekBy = useCallback(
    (delta: number) => {
      void seekTo(absoluteTime() + delta, !videoRef.current?.paused);
    },
    [absoluteTime, seekTo],
  );

  const selectAudio = useCallback(
    async (track: WebAudioTrack) => {
      const ss = sessionRef.current;
      setActiveMenu(null);
      if (ss.mode !== 'hls' || track.selected) return;
      const v = videoRef.current;
      const wasPlaying = v ? !v.paused : true;
      resumeOnReadyRef.current = wasPlaying;
      attachKeyRef.current = '';
      setSwitching(true);
      setBuffering(true);
      setError(null);
      try {
        const next = await api.webplayer.command({
          action: 'setAudio',
          index: track.index,
          positionSeconds: absoluteTime(),
        });
        if (next) queryClient.setQueryData(WEBPLAYER_KEY, next);
        toast(`Audio: ${track.title ?? track.language ?? `Track ${track.index}`}`, 'info');
      } catch (err) {
        setSwitching(false);
        setBuffering(false);
        toast(errorMessage(err), 'error');
      }
    },
    [absoluteTime, queryClient],
  );

  const applyVolume = useCallback((next: number) => {
    const value = clamp(next, 0, 1);
    setVolume(value);
    if (value > 0 && stateRef.current.muted) {
      setMuted(false);
      if (videoRef.current) videoRef.current.muted = false;
    }
    if (videoRef.current) videoRef.current.volume = value;
  }, []);

  const toggleMute = useCallback(() => {
    const next = !stateRef.current.muted;
    setMuted(next);
    if (videoRef.current) videoRef.current.muted = next;
  }, []);

  const applySpeed = useCallback(
    async (value: number) => {
      setActiveMenu(null);
      const v = videoRef.current;
      const ss = sessionRef.current;
      const currentStream = ss.streamSpeed || 1;

      if (value <= NATIVE_MAX_SPEED) {
        if (currentStream > 1) {
          // Leaving a turbo epoch: ask FFmpeg for a normal 1x stream at the
          // current source position, then the new epoch attaches at `value`.
          const pos = absoluteTime();
          const wasPlaying = v ? !v.paused : true;
          resumeOnReadyRef.current = wasPlaying;
          setSwitching(true);
          setBuffering(true);
          setError(null);
          const previous = stateRef.current.speed;
          setSpeed(value);
          try {
            const next = await api.webplayer.command({
              action: 'setSpeed',
              speed: value,
              positionSeconds: pos,
            });
            if (next) queryClient.setQueryData(WEBPLAYER_KEY, next);
          } catch (err) {
            setSpeed(previous);
            setSwitching(false);
            setBuffering(false);
            toast(errorMessage(err), 'error');
          }
          return;
        }
        setSpeed(value);
        if (v) {
          v.playbackRate = value;
          const withPitch = v as HTMLVideoElement & { preservesPitch?: boolean };
          if ('preservesPitch' in withPitch) withPitch.preservesPitch = true;
        }
        return;
      }

      // Turbo (> 16x): FFmpeg bakes the speed into a time-compressed HLS epoch.
      if (ss.mode === 'hls' && Math.abs(currentStream - value) < 1e-6) return;
      const pos = absoluteTime();
      const wasPlaying = v ? !v.paused : true;
      resumeOnReadyRef.current = wasPlaying;
      setSwitching(true);
      setBuffering(true);
      setError(null);
      if (ss.mode === 'direct') v?.pause();
      try {
        const next = await api.webplayer.command({
          action: 'setSpeed',
          speed: value,
          positionSeconds: pos,
        });
        if (!next) return;
        setSpeed(value);
        setCurrentAbs(next.startOffsetSeconds);
        queryClient.setQueryData(WEBPLAYER_KEY, next);
      } catch (err) {
        setSwitching(false);
        setBuffering(false);
        toast(errorMessage(err), 'error');
      }
    },
    [absoluteTime, queryClient],
  );

  const toggleFullscreen = useCallback(() => {
    const el = shellRef.current;
    if (!el) return;
    if (!document.fullscreenElement) {
      void el.requestFullscreen?.().catch(() => undefined);
    } else {
      void document.exitFullscreen?.().catch(() => undefined);
    }
  }, []);

  useEffect(() => {
    const onChange = () => setFullscreen(Boolean(document.fullscreenElement));
    document.addEventListener('fullscreenchange', onChange);
    return () => document.removeEventListener('fullscreenchange', onChange);
  }, []);

  const commitSeekPreview = useCallback(() => {
    setSeekPreview((preview) => {
      if (preview !== null) {
        const resume = !videoRef.current?.paused;
        void seekTo(preview, resume || stateRef.current.playing);
      }
      return null;
    });
  }, [seekTo]);

  const updateSeekHover = useCallback(
    (clientX: number, input: HTMLInputElement) => {
      const dur = mediaDuration > 0 ? mediaDuration : session.durationSeconds;
      const rect = input.getBoundingClientRect();
      if (dur <= 0 || rect.width <= 0) {
        setSeekHover(null);
        return;
      }
      const pct = clamp((clientX - rect.left) / rect.width, 0, 1);
      setSeekHover({ pct, time: pct * dur });
    },
    [mediaDuration, session.durationSeconds],
  );

  // Subtitles: external add-on tracks fetched with the session's video hints.
  const subtitlesQuery = useQuery({
    queryKey: ['web-subtitles', session.mediaType, session.mediaId, session.episodeId ?? null, session.sessionId, subtitleTick],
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
    enabled: subtitleTick > 0 || Boolean(settings?.playback.subtitleLanguage?.trim()),
    staleTime: 5 * 60_000,
    retry: 1,
  });

  const runSubtitleSync = useCallback(
    async (nextCues: VttCue[], mode: 'auto' | 'manual') => {
      if (nextCues.length < 2) {
        setSubtitleSyncState('unmatched');
        return;
      }
      const seq = (subtitleSyncSeqRef.current += 1);
      setSubtitleSyncState('analyzing');
      try {
        const result = await api.webplayer.syncSubtitle(
          nextCues.slice(0, 5000).map((c) => ({ start: c.start, end: c.end })),
          absoluteTime(),
        );
        if (seq !== subtitleSyncSeqRef.current) return;
        setSubtitleSyncInfo({ confidence: result.confidence, margin: result.margin });
        if (result.confident) {
          setSubtitleOffset(result.offsetSeconds);
          setSubtitleSyncState('synced');
          if (mode === 'manual' || Math.abs(result.offsetSeconds) >= 0.05) {
            const sign = result.offsetSeconds > 0 ? '+' : '';
            toast(`Subtitles auto-synced (${sign}${result.offsetSeconds.toFixed(2)}s)`, 'success');
          }
        } else {
          if (mode === 'auto') setSubtitleOffset(0);
          setSubtitleSyncState('unmatched');
          if (mode === 'manual') {
            toast('Auto-sync found no confident match — nudge the timing manually.', 'info');
          }
        }
      } catch (err) {
        if (seq !== subtitleSyncSeqRef.current) return;
        setSubtitleSyncState('error');
        if (mode === 'manual') {
          toast(`Subtitle auto-sync failed: ${errorMessage(err)}`, 'error');
        }
      }
    },
    [absoluteTime],
  );

  const nudgeSubtitleOffset = useCallback((delta: number) => {
    subtitleSyncSeqRef.current += 1;
    setSubtitleSyncState('idle');
    setSubtitleSyncInfo(null);
    setSubtitleOffset((current) => Math.round((current + delta) * 100) / 100);
  }, []);

  const resetSubtitleOffset = useCallback(() => {
    subtitleSyncSeqRef.current += 1;
    setSubtitleSyncState('idle');
    setSubtitleSyncInfo(null);
    setSubtitleOffset(0);
  }, []);

  const selectSubtitle = useCallback(
    async (track: SubtitleTrack | null) => {
      setActiveMenu(null);
      if (!track) {
        subtitleSyncSeqRef.current += 1;
        setSelectedSubtitleId(null);
        setSelectedSubtitleLabel(null);
        setSubtitleOffset(0);
        setSubtitleSyncState('idle');
        setSubtitleSyncInfo(null);
        setCues([]);
        return;
      }
      subtitleSyncSeqRef.current += 1;
      setSubtitleOffset(0);
      setSubtitleSyncState('idle');
      setSubtitleSyncInfo(null);
      setSubtitleLoading(true);
      try {
        const result = await api.streams.convertSubtitle({ url: track.url, format: track.format || null });
        const parsed = parseVtt(result.vtt);
        setCues(parsed);
        setSelectedSubtitleId(track.id);
        setSelectedSubtitleLabel(track.label || track.lang);
        void runSubtitleSync(parsed, 'auto');
      } catch (err) {
        toast(`Subtitle could not be loaded: ${errorMessage(err)}`, 'error');
      } finally {
        setSubtitleLoading(false);
      }
    },
    [runSubtitleSync],
  );

  // Auto-pick the preferred subtitle language once per session when available.
  useEffect(() => {
    const preferred = settings?.playback.subtitleLanguage?.trim().toLowerCase();
    if (!preferred || !subtitlesQuery.data || subtitleTick === 0) return;
    if (autoSubtitleTriedRef.current === session.sessionId) return;
    autoSubtitleTriedRef.current = session.sessionId;
    if (selectedSubtitleId) return;
    const match = subtitlesQuery.data.find((t) => {
      const lang = t.lang.toLowerCase();
      return lang === preferred || lang.startsWith(`${preferred}-`) || lang.startsWith(preferred);
    });
    if (match) void selectSubtitle(match);
  }, [settings, subtitlesQuery.data, subtitleTick, session.sessionId, selectedSubtitleId, selectSubtitle]);

  const openMenu = useCallback((menu: Exclude<MenuKind, null>) => {
    setActiveMenu((current) => {
      if (current === menu) return null;
      if (menu === 'subtitles') setSubtitleTick((t) => (t === 0 ? 1 : t + 1));
      return menu;
    });
  }, []);

  // Torrent HUD: seeders from the source candidate + live peers/speed/progress.
  const isTorrent = session.sourceType === 'torrent' || session.sourceType === 'magnet';
  const torrentQuery = useQuery({
    queryKey: ['player-torrents'],
    queryFn: api.player.torrents,
    refetchInterval: 1000,
    enabled: isTorrent,
  });
  const torrent = isTorrent
    ? (torrentQuery.data ?? []).find((t) => t.id === session.torrentId) ?? (torrentQuery.data ?? [])[0]
    : undefined;

  // --------------------------------------------------------------- visibility

  const wakeControls = useCallback(() => {
    setControlsVisible(true);
    if (hideTimerRef.current !== null) window.clearTimeout(hideTimerRef.current);
    hideTimerRef.current = window.setTimeout(() => {
      const st = stateRef.current;
      if (st.playing && !st.ended && !menuRef.current && !hoverControlsRef.current) {
        setControlsVisible(false);
      }
    }, CONTROLS_HIDE_MS);
  }, []);

  useEffect(() => {
    if (!playing || ended || activeMenu) {
      if (hideTimerRef.current !== null) window.clearTimeout(hideTimerRef.current);
      setControlsVisible(true);
      return;
    }
    wakeControls();
    return () => {
      if (hideTimerRef.current !== null) window.clearTimeout(hideTimerRef.current);
    };
  }, [playing, ended, activeMenu, wakeControls]);

  const actionsRef = useRef({ togglePlay, seekBy, applyVolume, toggleMute, toggleFullscreen, stopAndLeave });
  actionsRef.current = { togglePlay, seekBy, applyVolume, toggleMute, toggleFullscreen, stopAndLeave };

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (isTypingTarget(event.target)) return;
      const key = event.key;
      const target = event.target as HTMLElement | null;
      const tag = target?.tagName?.toLowerCase();
      if (key === 'Escape') {
        if (menuRef.current) {
          setActiveMenu(null);
          return;
        }
        if (document.fullscreenElement) {
          void document.exitFullscreen().catch(() => undefined);
          return;
        }
        void actionsRef.current.stopAndLeave();
        return;
      }
      if (key === ' ' || key === 'k' || key === 'K') {
        if (tag === 'button' || tag === 'a') return;
        event.preventDefault();
        wakeControls();
        actionsRef.current.togglePlay();
      } else if (key === 'ArrowLeft') {
        event.preventDefault();
        wakeControls();
        actionsRef.current.seekBy(event.shiftKey ? -skipLongSeconds : -skipSeconds);
      } else if (key === 'ArrowRight') {
        event.preventDefault();
        wakeControls();
        actionsRef.current.seekBy(event.shiftKey ? skipLongSeconds : skipSeconds);
      } else if (key === 'ArrowUp') {
        event.preventDefault();
        wakeControls();
        actionsRef.current.applyVolume(stateRef.current.volume + 0.05);
      } else if (key === 'ArrowDown') {
        event.preventDefault();
        wakeControls();
        actionsRef.current.applyVolume(stateRef.current.volume - 0.05);
      } else if (key === 'm' || key === 'M') {
        wakeControls();
        actionsRef.current.toggleMute();
      } else if (key === 'f' || key === 'F') {
        wakeControls();
        actionsRef.current.toggleFullscreen();
      } else if (key === 's' || key === 'S') {
        wakeControls();
        setShowStats((v) => !v);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [wakeControls, skipSeconds, skipLongSeconds]);

  // -------------------------------------------------------------- video events

  const handleTimeUpdate = useCallback(() => {
    const now = performance.now();
    if (now - lastUiTickRef.current > 160) {
      lastUiTickRef.current = now;
      setCurrentAbs(absoluteTime());
    }
    if (stateRef.current.playing && Date.now() - lastSaveRef.current > 4800 && !stoppedRef.current) {
      lastSaveRef.current = Date.now();
      void persistRef.current.persistProgress(false);
    }
  }, [absoluteTime]);

  const handleEnded = useCallback(() => {
    setPlaying(false);
    setEnded(true);
    setBuffering(false);
    setControlsVisible(true);
    void persistRef.current.persistProgress(true).then(() => persistRef.current.sendHistoryOnce(true));
    for (const key of ['home', 'library', 'progress', 'history']) {
      void queryClient.invalidateQueries({ queryKey: [key] });
    }
  }, [queryClient]);

  const goNext = useCallback(() => {
    const next = sessionRef.current.nextEpisode;
    if (!next) return;
    const ss = sessionRef.current;
    const params = new URLSearchParams({ play: '1', episode: next.videoId });
    void stopAndLeaveRef.current(
      `/details/${encodeURIComponent(ss.mediaType)}/${encodeURIComponent(ss.mediaId)}?${params.toString()}`,
    );
  }, []);

  const handleStageClick = useCallback(
    (event: ReactMouseEvent) => {
      const target = event.target as HTMLElement;
      if (target.closest('[data-player-control]')) return;
      if (!controlsVisibleRef.current) {
        wakeControls();
        return;
      }
      wakeControls();
      togglePlay();
    },
    [togglePlay, wakeControls],
  );

  // ---------------------------------------------------------------- derived UI

  const duration = mediaDuration > 0 ? mediaDuration : session.durationSeconds;
  const displayTime = seekPreview ?? currentAbs;
  const progressPct = duration > 0 ? clamp((displayTime / duration) * 100, 0, 100) : 0;
  const activeCueText = useMemo(
    () => activeCue(cues, currentAbs - subtitleOffset)?.text ?? null,
    [cues, currentAbs, subtitleOffset],
  );
  const formatSubtitleOffset = (value: number) => {
    const rounded = Math.round(value * 100) / 100;
    return `${rounded > 0 ? '+' : ''}${rounded.toFixed(2)}s`;
  };
  const subtitleSyncStatus =
    subtitleSyncState === 'analyzing'
      ? 'Analysing audio…'
      : subtitleSyncState === 'synced'
        ? `Auto-matched ${formatSubtitleOffset(subtitleOffset)}${subtitleSyncInfo ? ` ? ${Math.round(subtitleSyncInfo.confidence * 100)}%` : ''}`
        : subtitleSyncState === 'unmatched'
          ? 'No confident match'
          : subtitleSyncState === 'error'
            ? 'Auto-sync unavailable'
            : subtitleOffset !== 0
              ? 'Manual offset'
              : 'Auto-sync ready';
  const audioTracks = session.audioTracks ?? [];
  const selectedAudio = audioTracks.find((t) => t.selected) ?? audioTracks[0];
  const showLoading = !error && (switching || session.status === 'preparing' || buffering) && !ended;
  const hidden = !controlsVisible;

  const engineLabel = session.mode === 'direct' ? 'Embedded · native video' : 'Embedded · FFmpeg HLS';
  const videoEl = videoRef.current;
  const droppedFrames = videoEl?.getVideoPlaybackQuality?.().droppedVideoFrames ?? null;
  const resolution = videoEl && videoEl.videoWidth > 0 ? `${videoEl.videoWidth}×${videoEl.videoHeight}` : '—';
  let bufferedAhead: number | null = null;
  if (videoEl && videoEl.buffered.length > 0) {
    try {
      bufferedAhead = Math.max(0, videoEl.buffered.end(videoEl.buffered.length - 1) - videoEl.currentTime);
    } catch {
      bufferedAhead = null;
    }
  }

  const subtitleTracks = subtitlesQuery.data ?? [];

  return (
    <div
      ref={shellRef}
      className={cn(SHELL_CLASS, hidden && 'cursor-none')}
      onPointerMove={wakeControls}
      onMouseLeave={() => {
        hoverControlsRef.current = false;
        wakeControls();
      }}
    >
      {/* Video surface */}
      {session.poster || session.background ? (
        <img
          src={session.background ?? session.poster ?? undefined}
          alt=""
          aria-hidden="true"
          className="absolute inset-0 h-full w-full scale-105 object-cover opacity-20 blur-2xl"
        />
      ) : null}
      <video
        ref={videoRef}
        className="absolute inset-0 h-full w-full bg-black object-contain"
        playsInline
        preload="auto"
        onClick={handleStageClick}
        onPlay={() => {
          setPlaying(true);
          setEnded(false);
        }}
        onPlaying={() => {
          setPlaying(true);
          setBuffering(false);
          setSwitching(false);
        }}
        onPause={() => {
          setPlaying(false);
          setBuffering(false);
        }}
        onWaiting={() => {
          if (!stateRef.current.ended) setBuffering(true);
        }}
        onCanPlay={() => setBuffering(false)}
        onLoadedMetadata={(e) => {
          const v = e.currentTarget;
          if (sessionRef.current.mode === 'direct' && Number.isFinite(v.duration) && v.duration > 0) {
            setMediaDuration(v.duration);
          }
        }}
        onTimeUpdate={handleTimeUpdate}
        onEnded={handleEnded}
        onError={() => {
          if (sessionRef.current.mode === 'direct') {
            setBuffering(false);
            setError('This video could not be played in the app window (unsupported container or codec). Try another source or switch Player engine to mpv in Settings → Playback.');
          }
        }}
      />

      {/* Center click target when controls are hidden */}
      <div className="absolute inset-0 z-10" onClick={handleStageClick} aria-hidden="true" />

      {/* Subtitle cue overlay */}
      {activeCueText && !error ? (
        <div className="pointer-events-none absolute inset-x-0 bottom-[118px] z-20 flex justify-center px-6 sm:px-12">
          <p className="max-w-4xl whitespace-pre-line text-center text-[1.2rem] font-semibold leading-snug text-white [text-shadow:0_2px_8px_rgba(0,0,0,0.95),0_0_3px_#000] sm:text-[1.45rem]">
            {activeCueText}
          </p>
        </div>
      ) : null}

      {/* Top bar */}
      <div
        data-player-control
        className={cn(
          'absolute inset-x-0 top-0 z-30 flex items-start gap-3 bg-gradient-to-b from-black/85 via-black/45 to-transparent px-4 pb-10 pt-3 transition-opacity duration-300 sm:px-6',
          hidden ? 'pointer-events-none opacity-0' : 'opacity-100',
        )}
      >
        <button
          type="button"
          onClick={() => void stopAndLeave()}
          aria-label="Stop playback and go back"
          title="Stop and go back (Esc)"
          className="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-full border border-white/10 bg-black/30 text-white/90 backdrop-blur transition-colors hover:border-white/25 hover:bg-white/15"
        >
          <ArrowLeft className="h-5 w-5" />
        </button>
        <div className="min-w-0 flex-1 pt-0.5">
          <h1 className="truncate font-display text-lg font-bold leading-tight text-white sm:text-xl">{session.title}</h1>
          <div className="mt-1 flex flex-wrap items-center gap-1.5 text-[0.72rem] text-white/75">
            {session.episodeTitle || session.season != null || session.episode != null ? (
              <span className="rounded bg-white/10 px-1.5 py-0.5 font-medium">
                {session.season != null && session.episode != null
                  ? `S${String(session.season).padStart(2, '0')}E${String(session.episode).padStart(2, '0')}`
                  : 'Episode'}
                {session.episodeTitle ? ` · ${session.episodeTitle}` : ''}
              </span>
            ) : null}
            <span className="inline-flex items-center gap-1.5 rounded-full border border-white/15 bg-black/35 px-2 py-0.5 backdrop-blur">
              <span className="h-1.5 w-1.5 rounded-full bg-brand" aria-hidden="true" />
              {session.providerName}
              {session.quality ? ` · ${session.quality}` : ''}
              {session.sourceType === 'torrent' || session.sourceType === 'magnet' ? ' · Torrent' : ''}
              {session.mode === 'hls' ? ' · HLS' : ''}
            </span>
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            onClick={() => navigate(`/details/${encodeURIComponent(session.mediaType)}/${encodeURIComponent(session.mediaId)}`)}
            aria-label="Open title details"
            title="Title details"
            className="inline-flex h-10 w-10 items-center justify-center rounded-full border border-white/10 bg-black/30 text-white/90 backdrop-blur transition-colors hover:border-white/25 hover:bg-white/15"
          >
            <span className="text-[0.7rem] font-bold">i</span>
          </button>
          <button
            type="button"
            onClick={() => setShowStats((v) => !v)}
            aria-label="Playback stats (s)"
            aria-pressed={showStats}
            title="Playback stats (s)"
            className={cn(
              'inline-flex h-10 w-10 items-center justify-center rounded-full border backdrop-blur transition-colors',
              showStats
                ? 'border-brand/60 bg-brand/25 text-white'
                : 'border-white/10 bg-black/30 text-white/90 hover:border-white/25 hover:bg-white/15',
            )}
          >
            <Activity className="h-[18px] w-[18px]" />
          </button>
          <button
            type="button"
            onClick={toggleFullscreen}
            aria-label={fullscreen ? 'Exit fullscreen (f)' : 'Fullscreen (f)'}
            title={fullscreen ? 'Exit fullscreen (f)' : 'Fullscreen (f)'}
            className="inline-flex h-10 w-10 items-center justify-center rounded-full border border-white/10 bg-black/30 text-white/90 backdrop-blur transition-colors hover:border-white/25 hover:bg-white/15"
          >
            {fullscreen ? <Minimize className="h-[18px] w-[18px]" /> : <Maximize className="h-[18px] w-[18px]" />}
          </button>
        </div>
      </div>

      {/* Torrent / peers HUD */}
      {isTorrent ? (
        <div
          data-torrent-hud
          aria-hidden={hidden || undefined}
          className={cn(
            'pointer-events-none absolute left-4 top-24 z-20 w-[min(340px,calc(100vw-2rem))] rounded-xl border border-white/10 bg-black/60 px-3.5 py-2.5 text-xs text-white/85 backdrop-blur-md transition-opacity duration-300 sm:left-6',
            hidden ? 'opacity-0' : 'opacity-100',
          )}
        >
          <div className="flex items-center justify-between gap-2">
            <span className="truncate font-semibold text-white">{torrent?.name ?? session.sourceTitle}</span>
            <span className="shrink-0 tabular-nums text-white/70">
              {torrent ? `${Math.round(torrent.progress * 100)}%` : 'connecting…'}
            </span>
          </div>
          <div className="mt-1.5 h-1 w-full overflow-hidden rounded-full bg-white/15">
            <div
              className="h-full rounded-full bg-brand transition-[width] duration-500"
              style={{ width: `${Math.max(2, Math.round((torrent?.progress ?? 0) * 100))}%` }}
            />
          </div>
          <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-0.5 tabular-nums text-white/75">
            <span>
              ↓ {torrent ? `${formatBytes(torrent.downloadSpeedBps)}/s` : '—'}
              {torrent ? ` · ${formatBytes(torrent.downloadedBytes)} / ${formatBytes(torrent.totalBytes)}` : ''}
            </span>
          </div>
          <div className="mt-0.5 flex flex-wrap items-center gap-x-3 tabular-nums text-white/75">
            <span>
              Seeds <span className="font-semibold text-success">{session.seeders ?? '—'}</span>
            </span>
            <span>
              Peers <span className="font-semibold text-white">{torrent?.peers ?? '—'}</span>
            </span>
            <span className="text-white/50">↑ 0 B/s</span>
          </div>
        </div>
      ) : null}

      {/* Stats panel */}
      {showStats ? (
        <div
          data-player-control
          className="glass-panel absolute right-4 top-24 z-30 w-[min(320px,calc(100vw-2rem))] rounded-xl px-4 py-3 text-xs text-copy-secondary sm:right-6"
        >
          <div className="mb-2 flex items-center justify-between">
            <span className="eyebrow !tracking-[0.18em] text-white/80">Playback stats</span>
            <span className="inline-flex items-center gap-1.5 text-success">
              <span className="h-1.5 w-1.5 rounded-full bg-success" aria-hidden="true" /> {playing ? 'playing' : ended ? 'ended' : 'paused'}
            </span>
          </div>
          <dl className="space-y-1.5">
            {[
              ['Engine', engineLabel],
              ['Provider', `${session.providerName}${session.quality ? ` · ${session.quality}` : ''}`],
              ['Resolution', resolution],
              ['Speed', `${formatSpeed(speed)} · ${(session.streamSpeed ?? 1) > 1 ? `FFmpeg turbo stream (${formatSpeed(session.streamSpeed ?? 1)} baked in)` : 'native video'}`],
              ['Position', `${formatSeconds(currentAbs)} / ${formatSeconds(duration)}`],
              ['Buffered ahead', bufferedAhead !== null ? formatSeconds(bufferedAhead) : '—'],
              ['Dropped frames', droppedFrames !== null ? String(droppedFrames) : '—'],
              ['Audio stream', selectedAudio ? trackLabel(selectedAudio, 0) : 'none'],
              ['Audio tracks', audioTracks.length ? `${audioTracks.length} (${trackMeta(selectedAudio ?? audioTracks[0]!)})` : '—'],
              [
                'Subtitles',
                `${selectedSubtitleLabel ?? 'off'}${subtitleOffset !== 0 ? ` · ${formatSubtitleOffset(subtitleOffset)}` : ''}`,
              ],
              ...(isTorrent
                ? ([
                    ['Seeders', String(session.seeders ?? '—')],
                    ['Peers', String(torrent?.peers ?? '—')],
                    ['Torrent', torrent ? `${Math.round(torrent.progress * 100)}% · ↓ ${formatBytes(torrent.downloadSpeedBps)}/s` : 'connecting'],
                    ['Upload', '0 B/s (disabled)'],
                  ] as [string, string][])
                : []),
            ].map(([label, value]) => (
              <div key={label} className="flex items-start justify-between gap-3">
                <dt className="shrink-0 text-copy-muted">{label}</dt>
                <dd className="truncate text-right font-medium text-white/90" title={value}>
                  {value}
                </dd>
              </div>
            ))}
          </dl>
        </div>
      ) : null}

      {/* Loading overlay */}
      {showLoading ? (
        <div className="pointer-events-none absolute inset-0 z-20 flex flex-col items-center justify-center gap-3 bg-black/35">
          <div className="inline-flex h-16 w-16 items-center justify-center rounded-full border border-white/10 bg-black/55 backdrop-blur">
            <Loader2 className="h-7 w-7 animate-spin text-white" />
          </div>
          <p className="text-sm font-medium text-white/85 drop-shadow">
            {switching || session.status === 'preparing'
              ? session.mode === 'hls'
                ? 'Preparing stream…'
                : 'Buffering…'
              : 'Buffering…'}
          </p>
        </div>
      ) : null}

      {/* Error overlay */}
      {error ? (
        <div className="absolute inset-0 z-40 flex items-center justify-center bg-black/80 px-4 backdrop-blur-sm">
          <div className="glass-panel w-full max-w-lg rounded-2xl p-6 text-center">
            <div className="mx-auto mb-4 flex h-12 w-12 items-center justify-center rounded-full bg-brand/15 text-[#ff6b72]">
              <RotateCw className="h-5 w-5" />
            </div>
            <h2 className="font-display text-xl font-bold text-white">Playback stopped</h2>
            <p className="mt-2 text-sm leading-relaxed text-copy-secondary">{error}</p>
            <div className="mt-6 flex flex-wrap items-center justify-center gap-2.5">
              <Button
                variant="primary"
                onClick={() => {
                  setError(null);
                  attachKeyRef.current = '';
                  resumeOnReadyRef.current = true;
                  void seekTo(currentAbs, true);
                }}
              >
                Retry
              </Button>
              <Button variant="secondary" onClick={() => void stopAndLeave()}>
                Back
              </Button>
              <Button
                variant="ghost"
                onClick={() => {
                  const ss = sessionRef.current;
                  const params = new URLSearchParams({ play: '1' });
                  if (ss.episodeId) params.set('episode', ss.episodeId);
                  void stopAndLeave(
                    `/details/${encodeURIComponent(ss.mediaType)}/${encodeURIComponent(ss.mediaId)}?${params.toString()}`,
                  );
                }}
              >
                Try different source
              </Button>
            </div>
          </div>
        </div>
      ) : null}

      {/* Ended overlay */}
      {ended && !error ? (
        <div className="absolute inset-0 z-40 flex items-center justify-center bg-black/70 px-4 backdrop-blur-sm">
          <div className="text-center">
            <p className="eyebrow mb-2">Finished</p>
            <h2 className="font-display text-2xl font-bold text-white sm:text-3xl">{session.title}</h2>
            {session.episodeTitle ? <p className="mt-1 text-sm text-copy-secondary">{session.episodeTitle}</p> : null}
            <div className="mt-6 flex flex-wrap items-center justify-center gap-3">
              <Button variant="light" size="lg" icon={<RotateCcw className="h-4 w-4" />} onClick={() => void seekTo(0, true)}>
                Replay
              </Button>
              {session.nextEpisode ? (
                <Button variant="primary" size="lg" icon={<SkipForward className="h-4 w-4" />} onClick={goNext}>
                  Next episode
                </Button>
              ) : null}
              <Button variant="secondary" size="lg" onClick={() => void stopAndLeave()}>
                Back
              </Button>
            </div>
          </div>
        </div>
      ) : null}

      {/* Menus */}
      {activeMenu ? (
        <div
          data-player-control
          className="glass-panel absolute bottom-[104px] right-4 z-40 max-h-[52vh] w-[min(290px,calc(100vw-2rem))] overflow-y-auto rounded-xl p-2 scrollbar-thin sm:right-6"
        >
          {activeMenu === 'speed' ? (
            <div role="menu" aria-label="Playback speed">
              <p className="px-2 pb-1.5 pt-1 text-[0.68rem] font-semibold uppercase tracking-[0.14em] text-copy-muted">Playback speed</p>
              {SPEEDS.map((value) => (
                <button
                  key={value}
                  type="button"
                  role="menuitemradio"
                  aria-checked={speed === value}
                  onClick={() => applySpeed(value)}
                  className={cn(
                    'flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-sm transition-colors',
                    speed === value ? 'bg-white/[0.1] text-white' : 'text-copy-secondary hover:bg-white/[0.06] hover:text-white',
                  )}
                >
                  {formatSpeed(value)}
                  {speed === value ? <Check className="h-4 w-4 text-brand-hover" /> : null}
                </button>
              ))}
              <p className="px-2.5 pb-1 pt-2 text-[0.7rem] leading-relaxed text-copy-muted">
                Up to 16× plays natively in the webview. 25× and 50× switch to an FFmpeg time-compressed stream (heavier CPU; audio speeds up with pitch preserved).
              </p>
            </div>
          ) : null}

          {activeMenu === 'audio' ? (
            <div role="menu" aria-label="Audio track">
              <p className="px-2 pb-1.5 pt-1 text-[0.68rem] font-semibold uppercase tracking-[0.14em] text-copy-muted">Audio</p>
              {audioTracks.length === 0 ? (
                <p className="px-2.5 py-3 text-sm text-copy-secondary">No audio streams reported for this source.</p>
              ) : (
                audioTracks.map((track, index) => (
                  <button
                    key={track.index}
                    type="button"
                    role="menuitemradio"
                    aria-checked={track.selected}
                    onClick={() => void selectAudio(track)}
                    className={cn(
                      'flex w-full items-start justify-between gap-2 rounded-lg px-2.5 py-2 text-left transition-colors',
                      track.selected ? 'bg-white/[0.1] text-white' : 'text-copy-secondary hover:bg-white/[0.06] hover:text-white',
                    )}
                  >
                    <span className="min-w-0">
                      <span className="block truncate text-sm font-medium">{trackLabel(track, index)}</span>
                      {trackMeta(track) ? <span className="mt-0.5 block text-[0.7rem] text-copy-muted">{trackMeta(track)}</span> : null}
                    </span>
                    {track.selected ? <Check className="mt-0.5 h-4 w-4 shrink-0 text-brand-hover" /> : null}
                  </button>
                ))
              )}
              {session.mode === 'direct' ? (
                <p className="px-2.5 pb-1 pt-1.5 text-[0.7rem] leading-relaxed text-copy-muted">
                  Direct MP4/WebM streams expose a single default audio track. Transcode-backed streams (HLS, MKV, torrents) list every embedded audio track here.
                </p>
              ) : null}
            </div>
          ) : null}

          {activeMenu === 'subtitles' ? (
            <div role="menu" aria-label="Subtitles">
              <p className="px-2 pb-1.5 pt-1 text-[0.68rem] font-semibold uppercase tracking-[0.14em] text-copy-muted">Subtitles</p>
              <div className="mb-1.5 rounded-lg border border-white/[0.07] bg-white/[0.025] p-2">
                <div className="flex items-center justify-between gap-2 px-0.5">
                  <span className="text-[0.66rem] font-semibold uppercase tracking-[0.12em] text-copy-muted">Subtitle timing</span>
                  <span className="text-xs font-semibold tabular-nums text-white/90">{formatSubtitleOffset(subtitleOffset)}</span>
                </div>
                <div className="mt-2 grid grid-cols-4 gap-1">
                  {([
                    ['-5s', -5, 'Shift subtitles 5 seconds earlier'],
                    ['-0.5s', -0.5, 'Shift subtitles 0.5 seconds earlier'],
                    ['+0.5s', 0.5, 'Shift subtitles 0.5 seconds later'],
                    ['+5s', 5, 'Shift subtitles 5 seconds later'],
                  ] as [string, number, string][]).map(([label, delta, title]) => (
                    <button
                      key={label}
                      type="button"
                      disabled={cues.length === 0}
                      title={title}
                      aria-label={title}
                      onClick={() => nudgeSubtitleOffset(delta)}
                      className="rounded-md border border-white/10 bg-white/[0.04] px-1 py-1.5 text-[0.7rem] font-semibold tabular-nums text-white/85 transition-colors hover:bg-white/10 hover:text-white disabled:opacity-40"
                    >
                      {label}
                    </button>
                  ))}
                </div>
                <div className="mt-1.5 flex items-center gap-1.5">
                  <button
                    type="button"
                    disabled={cues.length < 2 || subtitleSyncState === 'analyzing'}
                    onClick={() => void runSubtitleSync(cues, 'manual')}
                    className="shrink-0 rounded-md border border-brand/40 bg-brand/15 px-2 py-1 text-[0.7rem] font-semibold text-white transition-colors hover:bg-brand/25 disabled:opacity-40"
                  >
                    Auto-sync
                  </button>
                  <button
                    type="button"
                    disabled={subtitleOffset === 0 && subtitleSyncState === 'idle'}
                    onClick={resetSubtitleOffset}
                    className="shrink-0 rounded-md border border-white/10 px-2 py-1 text-[0.7rem] font-medium text-copy-secondary transition-colors hover:bg-white/10 hover:text-white disabled:opacity-40"
                  >
                    Reset
                  </button>
                  <span role="status" className="min-w-0 flex-1 truncate text-[0.66rem] text-copy-muted" title={subtitleSyncStatus}>
                    {subtitleSyncStatus}
                  </span>
                </div>
              </div>
              <button
                type="button"
                role="menuitemradio"
                aria-checked={!selectedSubtitleId}
                onClick={() => void selectSubtitle(null)}
                className={cn(
                  'flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-sm transition-colors',
                  !selectedSubtitleId ? 'bg-white/[0.1] text-white' : 'text-copy-secondary hover:bg-white/[0.06] hover:text-white',
                )}
              >
                Off
                {!selectedSubtitleId ? <Check className="h-4 w-4 text-brand-hover" /> : null}
              </button>
              {subtitleLoading ? (
                <p className="flex items-center gap-2 px-2.5 py-2 text-sm text-copy-secondary">
                  <Loader2 className="h-4 w-4 animate-spin" /> Loading subtitle…
                </p>
              ) : null}
              {subtitlesQuery.isLoading ? (
                <p className="flex items-center gap-2 px-2.5 py-2 text-sm text-copy-secondary">
                  <Loader2 className="h-4 w-4 animate-spin" /> Searching subtitle add-ons…
                </p>
              ) : null}
              {subtitlesQuery.isError ? (
                <div className="px-2.5 py-2 text-xs text-copy-secondary">
                  <p className="text-[#ff8b90]">{errorMessage(subtitlesQuery.error)}</p>
                  <button
                    type="button"
                    onClick={() => void subtitlesQuery.refetch()}
                    className="mt-1.5 text-xs font-semibold text-white hover:underline"
                  >
                    Try again
                  </button>
                </div>
              ) : null}
              {!subtitlesQuery.isLoading && !subtitlesQuery.isError && subtitleTracks.length === 0 ? (
                <p className="px-2.5 py-2.5 text-xs leading-relaxed text-copy-secondary">
                  No subtitle tracks found. Install a subtitle add-on (for example OpenSubtitles v3) in Add-ons.
                </p>
              ) : null}
              {subtitleTracks.slice(0, 60).map((track) => {
                const active = selectedSubtitleId === track.id;
                return (
                  <button
                    key={track.id}
                    type="button"
                    role="menuitemradio"
                    aria-checked={active}
                    disabled={subtitleLoading}
                    onClick={() => void selectSubtitle(track)}
                    className={cn(
                      'flex w-full items-start justify-between gap-2 rounded-lg px-2.5 py-2 text-left transition-colors disabled:opacity-60',
                      active ? 'bg-white/[0.1] text-white' : 'text-copy-secondary hover:bg-white/[0.06] hover:text-white',
                    )}
                  >
                    <span className="min-w-0">
                      <span className="block truncate text-sm">{track.label}</span>
                      <span className="mt-0.5 block text-[0.68rem] uppercase tracking-wide text-copy-muted">
                        {track.lang}
                        {track.addonName ? ` · ${track.addonName}` : ''}
                      </span>
                    </span>
                    {active ? <Check className="mt-0.5 h-4 w-4 shrink-0 text-brand-hover" /> : null}
                  </button>
                );
              })}
            </div>
          ) : null}
        </div>
      ) : null}

      {/* Bottom controls */}
      <div
        data-player-control
        onMouseEnter={() => {
          hoverControlsRef.current = true;
          wakeControls();
        }}
        onMouseLeave={() => {
          hoverControlsRef.current = false;
          wakeControls();
        }}
        onTouchStart={wakeControls}
        className={cn(
          'absolute inset-x-0 bottom-0 z-30 bg-gradient-to-t from-black/95 via-black/65 to-transparent px-4 pb-4 pt-14 transition-opacity duration-300 sm:px-6 sm:pb-5',
          hidden ? 'pointer-events-none opacity-0' : 'opacity-100',
        )}
      >
        {/* Seek row */}
        <div data-player-control className="flex items-center gap-3">
          <span className="w-12 shrink-0 text-right text-xs font-medium tabular-nums text-white/90 sm:w-14 sm:text-sm">
            {formatSeconds(displayTime)}
          </span>
          <div className="relative min-w-0 flex-1">
            <input
              type="range"
              min={0}
              max={Math.max(1, duration || 1)}
              step={1}
              value={Math.min(displayTime, Math.max(1, duration || 1))}
              disabled={duration <= 0}
              onChange={(event) => setSeekPreview(Number(event.target.value))}
              onPointerDown={(event) => updateSeekHover(event.clientX, event.currentTarget)}
              onPointerMove={(event) => updateSeekHover(event.clientX, event.currentTarget)}
              onPointerUp={commitSeekPreview}
              onPointerLeave={() => setSeekHover(null)}
              onPointerCancel={() => setSeekHover(null)}
              onBlur={() => setSeekHover(null)}
              onTouchEnd={commitSeekPreview}
              onKeyUp={(event) => {
                if (['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown'].includes(event.key)) {
                  commitSeekPreview();
                }
              }}
              aria-label="Seek"
              className="player-range w-full"
              style={{
                background: `linear-gradient(to right, var(--accent) ${progressPct}%, rgba(255,255,255,0.22) ${progressPct}%)`,
              }}
            />
            {seekHover && duration > 0 ? (
              <div
                role="tooltip"
                className="pointer-events-none absolute bottom-[calc(100%+14px)] z-20 -translate-x-1/2 whitespace-nowrap rounded-lg border border-white/15 bg-black/90 px-2.5 py-1.5 text-xs font-semibold tabular-nums text-white shadow-2xl backdrop-blur-md"
                style={{ left: `${clamp(seekHover.pct * 100, 6, 94)}%` }}
              >
                {formatSeconds(seekHover.time)}
                <span className="ml-1.5 text-[0.68rem] font-medium text-white/55">
                  {Math.round(seekHover.pct * 100)}%
                </span>
              </div>
            ) : null}
          </div>
          <span className="w-12 shrink-0 text-xs font-medium tabular-nums text-white/70 sm:w-14 sm:text-sm">{formatSeconds(duration)}</span>
        </div>

        {/* Buttons row */}
        <div className="mt-3 flex items-center justify-between gap-3">
          <div className="flex items-center gap-1.5 sm:gap-2">
            <button
              type="button"
              onClick={togglePlay}
              aria-label={ended ? 'Replay' : playing ? 'Pause' : 'Play'}
              title={ended ? 'Replay' : playing ? 'Pause (k)' : 'Play (k)'}
              className="inline-flex h-11 w-11 items-center justify-center rounded-full bg-white text-ink shadow-lg transition-transform hover:scale-105 active:scale-95"
            >
              {ended ? (
                <RotateCcw className="h-5 w-5" />
              ) : playing ? (
                <Pause className="h-5 w-5 fill-current" />
              ) : (
                <Play className="ml-0.5 h-5 w-5 fill-current" />
              )}
            </button>
            <button
              type="button"
              onClick={() => seekBy(-skipSeconds)}
              aria-label={`Back ${skipSeconds} seconds`}
              title={`Back ${skipSeconds}s (← · Shift ← ${skipLongSeconds}s)`}
              className="inline-flex h-10 w-10 items-center justify-center rounded-full text-white/85 transition-colors hover:bg-white/10 hover:text-white"
            >
              <RotateCcw className="h-5 w-5" />
            </button>
            <button
              type="button"
              onClick={() => seekBy(skipSeconds)}
              aria-label={`Forward ${skipSeconds} seconds`}
              title={`Forward ${skipSeconds}s (→ · Shift → ${skipLongSeconds}s)`}
              className="inline-flex h-10 w-10 items-center justify-center rounded-full text-white/85 transition-colors hover:bg-white/10 hover:text-white"
            >
              <RotateCw className="h-5 w-5" />
            </button>
            {session.nextEpisode ? (
              <button
                type="button"
                onClick={goNext}
                aria-label="Next episode"
                title={`Next episode: ${session.nextEpisode.title}`}
                className="inline-flex h-10 w-10 items-center justify-center rounded-full text-white/85 transition-colors hover:bg-white/10 hover:text-white"
              >
                <SkipForward className="h-5 w-5" />
              </button>
            ) : null}

            {/* Volume */}
            <div className="ml-1 hidden items-center gap-1.5 sm:flex">
              <button
                type="button"
                onClick={toggleMute}
                aria-label={muted ? 'Unmute' : 'Mute'}
                title={muted ? 'Unmute (m)' : 'Mute (m)'}
                className="inline-flex h-10 w-10 items-center justify-center rounded-full text-white/85 transition-colors hover:bg-white/10 hover:text-white"
              >
                {muted || volume === 0 ? <VolumeX className="h-5 w-5" /> : <Volume2 className="h-5 w-5" />}
              </button>
              <input
                type="range"
                min={0}
                max={1}
                step={0.01}
                value={muted ? 0 : volume}
                onChange={(event) => applyVolume(Number(event.target.value))}
                aria-label="Volume"
                className="player-range w-20 lg:w-24"
                style={{
                  background: `linear-gradient(to right, #fff ${(muted ? 0 : volume) * 100}%, rgba(255,255,255,0.22) ${(muted ? 0 : volume) * 100}%)`,
                }}
              />
            </div>
          </div>

          <div className="flex items-center gap-0.5 sm:gap-1">
            <button
              type="button"
              onClick={() => openMenu('speed')}
              aria-label={`Playback speed ${formatSpeed(speed)}`}
              aria-expanded={activeMenu === 'speed'}
              title="Playback speed"
              className="inline-flex h-10 items-center gap-1 rounded-full px-2.5 text-xs font-semibold text-white/85 transition-colors hover:bg-white/10 hover:text-white"
            >
              <Gauge className="h-[18px] w-[18px]" />
              <span className="tabular-nums">{formatSpeed(speed)}</span>
            </button>
            <button
              type="button"
              onClick={() => openMenu('subtitles')}
              aria-label="Subtitles"
              aria-expanded={activeMenu === 'subtitles'}
              title="Subtitles"
              className={cn(
                'inline-flex h-10 w-10 items-center justify-center rounded-full transition-colors hover:bg-white/10 hover:text-white',
                selectedSubtitleId ? 'text-brand-hover' : 'text-white/85',
              )}
            >
              {subtitleLoading ? <Loader2 className="h-[18px] w-[18px] animate-spin" /> : <Subtitles className="h-[18px] w-[18px]" />}
            </button>
            <button
              type="button"
              onClick={() => openMenu('audio')}
              aria-label={selectedAudio ? `Audio track: ${selectedAudio.title ?? selectedAudio.language ?? 'default'}` : 'Audio track'}
              aria-expanded={activeMenu === 'audio'}
              title="Audio track"
              className={cn(
                'inline-flex h-10 items-center gap-1 rounded-full px-2.5 transition-colors hover:bg-white/10 hover:text-white',
                audioTracks.length > 1 ? 'text-white/90' : 'text-white/70',
              )}
            >
              <AudioLines className="h-[18px] w-[18px]" />
              {audioTracks.length > 1 ? (
                <span className="hidden text-xs font-semibold tabular-nums sm:inline">{audioTracks.length}</span>
              ) : null}
            </button>
            <button
              type="button"
              onClick={() => setShowStats((v) => !v)}
              aria-label="Playback stats (s)"
              aria-pressed={showStats}
              title="Playback stats (s)"
              className={cn(
                'inline-flex h-10 w-10 items-center justify-center rounded-full transition-colors hover:bg-white/10 hover:text-white',
                showStats ? 'text-brand-hover' : 'text-white/85',
              )}
            >
              <Activity className="h-[18px] w-[18px]" />
            </button>
            <button
              type="button"
              onClick={toggleFullscreen}
              aria-label={fullscreen ? 'Exit fullscreen (f)' : 'Fullscreen (f)'}
              title={fullscreen ? 'Exit fullscreen (f)' : 'Fullscreen (f)'}
              className="inline-flex h-10 w-10 items-center justify-center rounded-full text-white/85 transition-colors hover:bg-white/10 hover:text-white"
            >
              {fullscreen ? <Minimize className="h-[18px] w-[18px]" /> : <Maximize className="h-[18px] w-[18px]" />}
            </button>
          </div>
        </div>
      </div>

      <Toaster placement="top-center" />
    </div>
  );
}
