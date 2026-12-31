import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import {
  ArrowLeft, Captions, Maximize, Minimize, Pause, Play, RotateCcw, RotateCw, SkipBack, SkipForward, Volume2, VolumeX, FastForward,
} from 'lucide-react';
import clsx from 'clsx';
import { fetchStreams, fetchSubtitles } from '@/lib/addons';
import { useStore, metaKeyOf } from '@/lib/store';
import { cueAt, fmtTime, parseStream, parseSubtitles } from '@/lib/format';
import type { ParsedStream, PlayingPayload, Stream, Subtitle, Video } from '@/lib/types';
import { Spinner } from '@/components/common';

const SPEEDS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4, 8, 16];
const nextEpisodeOf = (meta: PlayingPayload['meta'], current?: PlayingPayload['episode']): Video | null => {
  if (meta.type !== 'series' || !meta.videos?.length) return null;
  const eps = meta.videos
    .filter((v) => typeof v.season === 'number' && typeof v.episode === 'number' && (v.season || 0) > 0)
    .sort((a, b) => (a.season! - b.season!) || (a.episode! - b.episode!));
  const idx = eps.findIndex((e) => e.season === current?.season && e.episode === current?.episode);
  return idx >= 0 && idx + 1 < eps.length ? eps[idx + 1] : null;
};

interface Stats {
  speed: string;
  video: string;
  buffered: string;
}

export default function PlayerPage() {
  const { playing, clearPlayback, enabledAddons, settings, markWatched, progress, startPlayback, toast } = useStore();
  const navigate = useNavigate();
  const videoRef = useRef<HTMLVideoElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const hlsRef = useRef<{ destroy: () => void } | null>(null);
  const hideTimer = useRef<number | null>(null);
  const statsTimer = useRef<number | null>(null);
  const pinTimer = useRef<number | null>(null);
  const lastSaveRef = useRef(0);
  const statsSample = useRef<{ t: number; buffered: number; frames: number } | null>(null);

  const [retryTick, setRetryTick] = useState(0);
  const [isPlaying, setIsPlaying] = useState(false);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [buffered, setBuffered] = useState(0);
  const [volume, setVolume] = useState(1);
  const [muted, setMuted] = useState(false);
  const [speed, setSpeed] = useState(1);
  const [controlsVisible, setControlsVisible] = useState(true);
  const [menu, setMenu] = useState<'speed' | 'cc' | null>(null);
  const [preparing, setPreparing] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [ended, setEnded] = useState(false);
  const [hoverX, setHoverX] = useState<number | null>(null);
  const [dragging, setDragging] = useState(false);
  const [isFullscreen, setIsFullscreen] = useState(false);
  const [subs, setSubs] = useState<Subtitle[]>([]);
  const [subsLoading, setSubsLoading] = useState(false);
  const [activeSub, setActiveSub] = useState<Subtitle | null>(null);
  const [cues, setCues] = useState<Array<{ start: number; end: number; text: string }>>([]);
  const [subOffset, setSubOffset] = useState(0);
  const [statsHover, setStatsHover] = useState(false);
  const [statsPinned, setStatsPinned] = useState(false);
  const [stats, setStats] = useState<Stats>({ speed: '—', video: '—', buffered: '—' });
  const [countdown, setCountdown] = useState<number | null>(null);
  const [nextVideo, setNextVideo] = useState<Video | null>(null);
  const [nextError, setNextError] = useState<string | null>(null);
  const [resumeHint, setResumeHint] = useState<string | null>(null);

  const meta = playing?.meta;
  const episode = playing?.episode;
  const progressKey = playing ? `${metaKeyOf(playing.meta)}:${playing.episode?.id || 'main'}` : '';
  const activeMediaId = episode?.id || meta?.id || '';
  const playKey = playing ? `${progressKey}:${playing.stream.url || ''}` : '';
  const statsVisible = statsHover || statsPinned;

  const saveNow = useCallback(() => {
    const v = videoRef.current;
    if (!v || !playing || !isFinite(v.duration) || v.duration <= 0) return;
    markWatched(playing.meta, playing.episode, v.currentTime, v.duration);
  }, [playing, markWatched]);

  const resetHideTimer = useCallback(() => {
    setControlsVisible(true);
    if (hideTimer.current) window.clearTimeout(hideTimer.current);
    hideTimer.current = window.setTimeout(() => {
      const v = videoRef.current;
      if (v && !v.paused && !menu && !dragging) setControlsVisible(false);
    }, 3000);
  }, [menu, dragging]);

  // Redirect away when there is no active playback.
  useEffect(() => {
    if (!playing) navigate('/', { replace: true });
  }, [playing, navigate]);

  // Subtitles discovery for the active movie/episode.
  useEffect(() => {
    if (!meta || !activeMediaId) return;
    let cancelled = false;
    setSubs([]);
    setActiveSub(null);
    setCues([]);
    setSubOffset(0);
    setSubsLoading(true);
    fetchSubtitles(enabledAddons, meta.type, activeMediaId).then((list) => {
      if (cancelled) return;
      setSubs(list);
      setSubsLoading(false);
    }).catch(() => { if (!cancelled) setSubsLoading(false); });
    return () => { cancelled = true; };
  }, [meta, activeMediaId, enabledAddons]);

  // Video source lifecycle.
  useEffect(() => {
    const v = videoRef.current;
    if (!v || !playing || !playing.stream.url) return;
    let cancelled = false;
    setPreparing(true);
    setError(null);
    setEnded(false);
    setCountdown(null);
    setNextVideo(null);
    setNextError(null);
    setResumeHint(null);
    setIsPlaying(false);
    setCurrentTime(0);
    setDuration(0);
    setBuffered(0);
    setMenu(null);
    setSpeed(1);
    v.playbackRate = 1;
    const url = playing.stream.url;

    const startPlaybackAttempt = () => {
      if (cancelled) return;
      setPreparing(false);
      const resume = progress[progressKey]?.position || 0;
      if (resume > 5 && isFinite(v.duration) && v.duration > 0 && resume < v.duration - 10) {
        try { v.currentTime = resume; setResumeHint(`Resumed at ${fmtTime(resume)}`); } catch { /* ignore */ }
      }
      v.play().catch(() => { setIsPlaying(false); setControlsVisible(true); });
    };

    const isHls = /\.m3u8(\?|$)/i.test(url);
    if (isHls) {
      import('hls.js').then(({ default: Hls }) => {
        if (cancelled) return;
        if (Hls.isSupported()) {
          const hls = new Hls({ enableWorker: true, lowLatencyMode: false, backBufferLength: 60 });
          hlsRef.current = hls;
          hls.on(Hls.Events.MANIFEST_PARSED, () => startPlaybackAttempt());
          hls.on(Hls.Events.ERROR, (_evt, data) => {
            if (cancelled) return;
            if (data.fatal) {
              setPreparing(false);
              setError(data.type === 'networkError' ? 'The stream could not be reached (network error or missing CORS headers).' : 'The stream could not be decoded by the browser.');
            }
          });
          hls.loadSource(url);
          hls.attachMedia(v);
        } else if (v.canPlayType('application/vnd.apple.mpegurl')) {
          v.src = url;
          v.addEventListener('loadedmetadata', startPlaybackAttempt, { once: true });
          v.load();
        } else {
          setPreparing(false);
          setError('HLS playback is not supported in this browser.');
        }
      });
    } else {
      v.src = url;
      v.load();
      const onMeta = () => startPlaybackAttempt();
      v.addEventListener('loadedmetadata', onMeta, { once: true });
    }

    return () => {
      cancelled = true;
      if (hideTimer.current) window.clearTimeout(hideTimer.current);
      if (statsTimer.current) window.clearInterval(statsTimer.current);
      if (hlsRef.current) { hlsRef.current.destroy(); hlsRef.current = null; }
      try { v.pause(); } catch { /* ignore */ }
      v.removeAttribute('src');
      try { v.load(); } catch { /* ignore */ }
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [playKey, retryTick]);

  // Persist progress every 5 seconds while playing.
  useEffect(() => {
    if (!isPlaying || !playing) return;
    const t = window.setInterval(() => {
      const v = videoRef.current;
      if (v && !v.paused && isFinite(v.duration) && v.duration > 0) {
        markWatched(playing.meta, playing.episode, v.currentTime, v.duration);
      }
    }, 5000);
    return () => window.clearInterval(t);
  }, [isPlaying, playing, markWatched]);

  // Save on unmount / tab close.
  useEffect(() => {
    const onLeave = () => saveNow();
    window.addEventListener('pagehide', onLeave);
    window.addEventListener('beforeunload', onLeave);
    return () => {
      window.removeEventListener('pagehide', onLeave);
      window.removeEventListener('beforeunload', onLeave);
      saveNow();
    };
  }, [saveNow]);

  // Episode-ended countdown and autoplay-next.
  useEffect(() => {
    if (!ended || !playing) return;
    if (!nextVideo || !settings.autoplayNext) return;
    if (countdown === null) return;
    if (countdown <= 0) {
      const nextId = `${playing.meta.id}:${nextVideo.season}:${nextVideo.episode}`;
      setNextError(null);
      fetchStreams(enabledAddons, playing.meta.type, nextId).then((streams) => {
        const pick = streams.find((s) => !s.infoHash && s.url);
        if (!pick) { setNextError('No browser-playable source for the next episode.'); return; }
        startPlayback({
          meta: playing.meta,
          episode: { season: nextVideo.season, episode: nextVideo.episode, title: nextVideo.title, id: nextId },
          stream: pick,
          addonName: pick.addonName || 'Add-on',
          parsed: parseStream(pick),
        });
      }).catch(() => setNextError('Could not fetch sources for the next episode.'));
      return;
    }
    const t = window.setTimeout(() => setCountdown((c) => (c === null ? null : c - 1)), 1000);
    return () => window.clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ended, countdown, nextVideo, settings.autoplayNext]);

  // Keyboard shortcuts.
  useEffect(() => {
    if (!playing) return;
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA')) return;
      const v = videoRef.current;
      if (!v) return;
      switch (e.key.toLowerCase()) {
        case ' ':
        case 'k':
          e.preventDefault();
          togglePlay();
          break;
        case 'arrowleft':
          e.preventDefault();
          seekBy(-settings.skipBack);
          break;
        case 'arrowright':
          e.preventDefault();
          seekBy(settings.skipForward);
          break;
        case 'j':
          seekBy(-settings.longSkip);
          break;
        case 'l':
          seekBy(settings.longSkip);
          break;
        case 'arrowup':
          e.preventDefault();
          changeVolume(Math.min(1, v.volume + 0.05));
          break;
        case 'arrowdown':
          e.preventDefault();
          changeVolume(Math.max(0, v.volume - 0.05));
          break;
        case 'm':
          toggleMute();
          break;
        case 'f':
          toggleFullscreen();
          break;
        case 'escape':
          setMenu(null);
          break;
        case ',':
          changeSpeed(Math.max(0.25, Number((v.playbackRate - 0.25).toFixed(2))));
          break;
        case '.':
          changeSpeed(Math.min(16, Number((v.playbackRate + 0.25).toFixed(2))));
          break;
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [playing, settings.skipBack, settings.skipForward, settings.longSkip]);

  // Fullscreen tracking.
  useEffect(() => {
    const onFs = () => setIsFullscreen(Boolean(document.fullscreenElement));
    document.addEventListener('fullscreenchange', onFs);
    return () => document.removeEventListener('fullscreenchange', onFs);
  }, []);

  // Stats sampling while visible.
  useEffect(() => {
    if (!statsVisible || !playing) return;
    const sample = () => {
      const v = videoRef.current;
      if (!v) return;
      const now = performance.now();
      const q = typeof v.getVideoPlaybackQuality === 'function' ? v.getVideoPlaybackQuality() : null;
      let bufferedEnd = 0;
      try { if (v.buffered.length) bufferedEnd = v.buffered.end(v.buffered.length - 1); } catch { /* ignore */ }
      const frames = q?.totalVideoFrames ?? 0;
      const prev = statsSample.current;
      let speedText = '—';
      let bufferedText = '—';
      if (prev && now > prev.t) {
        const dt = (now - prev.t) / 1000;
        const rate = Math.max(0, (bufferedEnd - prev.buffered) / dt);
        const bitrate = playing.parsed.sizeBytes > 0 && v.duration > 0 ? (playing.parsed.sizeBytes * 8) / v.duration : 0;
        if (bitrate > 0) speedText = `${(rate * bitrate / 8 / 1e6).toFixed(2)} MB/s · ${rate.toFixed(2)}×`;
        bufferedText = `${fmtTime(bufferedEnd)} · ${rate.toFixed(2)}× realtime`;
      }
      statsSample.current = { t: now, buffered: bufferedEnd, frames };
      const fps = q && prev && now > prev.t ? ((frames - prev.frames) / ((now - prev.t) / 1000)) : 0;
      setStats({
        speed: speedText,
        video: v.videoWidth ? `${v.videoWidth}×${v.videoHeight}${fps > 0 ? ` · ${Math.round(fps)} fps` : ''}` : '—',
        buffered: bufferedText,
      });
    };
    sample();
    statsTimer.current = window.setInterval(sample, 700);
    return () => { if (statsTimer.current) window.clearInterval(statsTimer.current); statsSample.current = null; };
  }, [statsVisible, playing]);

  const togglePlay = () => {
    const v = videoRef.current;
    if (!v) return;
    if (v.paused) v.play().catch(() => undefined);
    else v.pause();
  };

  const seekBy = (delta: number) => {
    const v = videoRef.current;
    if (!v || !isFinite(v.duration)) return;
    v.currentTime = Math.min(Math.max(0, v.currentTime + delta), v.duration);
    resetHideTimer();
  };

  const seekTo = (time: number) => {
    const v = videoRef.current;
    if (!v || !isFinite(v.duration)) return;
    v.currentTime = Math.min(Math.max(0, time), v.duration);
  };

  const changeVolume = (next: number) => {
    const v = videoRef.current;
    if (!v) return;
    v.volume = Math.min(1, Math.max(0, next));
    v.muted = v.volume === 0;
    setVolume(v.volume);
    setMuted(v.muted);
  };

  const toggleMute = () => {
    const v = videoRef.current;
    if (!v) return;
    v.muted = !v.muted;
    setMuted(v.muted);
  };

  const changeSpeed = (next: number) => {
    const v = videoRef.current;
    if (v) v.playbackRate = next;
    setSpeed(next);
    setMenu(null);
    toast(`Playback speed ${next}×`);
  };

  const toggleFullscreen = async () => {
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else await containerRef.current?.requestFullscreen();
    } catch { /* fullscreen denied */ }
  };

  const goBack = () => {
    saveNow();
    clearPlayback();
    navigate('/');
  };

  const pickSubtitle = async (sub: Subtitle | null) => {
    if (!sub) {
      setActiveSub(null);
      setCues([]);
      setSubOffset(0);
      return;
    }
    try {
      toast(`Loading ${sub.lang.toUpperCase()} subtitles…`);
      const res = await fetch(sub.url);
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const text = await res.text();
      const parsed = parseSubtitles(text);
      if (!parsed.length) throw new Error('No cues found');
      setActiveSub(sub);
      setCues(parsed);
      setSubOffset(0);
    } catch (err) {
      toast(`Subtitle could not be loaded: ${err instanceof Error ? err.message : 'network/CORS error'}`, 'err');
    }
  };

  const onEnded = () => {
    setIsPlaying(false);
    setEnded(true);
    setControlsVisible(true);
    const v = videoRef.current;
    if (playing && v) markWatched(playing.meta, playing.episode, v.duration || v.currentTime, v.duration || 0);
    if (playing && settings.autoplayNext) {
      const nxt = nextEpisodeOf(playing.meta, playing.episode);
      if (nxt) {
        setNextVideo(nxt);
        setCountdown(5);
      } else {
        setNextVideo(null);
      }
    }
  };

  const onVideoError = () => {
    const v = videoRef.current;
    setPreparing(false);
    const code = v?.error?.code;
    const msg = code === 4 ? 'The browser cannot play this format or the stream URL refused the request (CORS).' : code === 3 ? 'The stream stalled or the data could not be decoded.' : code === 2 ? 'A network error interrupted the stream.' : 'The stream could not be played.';
    setError(msg);
  };

  const activeCue = cues.length ? cueAt(cues, currentTime * 1000 - subOffset * 1000) : '';
  const subLabel = activeSub ? activeSub.lang.slice(0, 2).toUpperCase() : 'Off';
  const subtitleNumber = useMemo(() => 0, []);
  void subtitleNumber;

  if (!playing) return null;

  const barRatio = duration > 0 ? Math.min(1, currentTime / duration) : 0;
  const pct = (clientX: number, rect: DOMRect) => Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));

  const handleBarDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!duration) return;
    const rect = e.currentTarget.getBoundingClientRect();
    setDragging(true);
    e.currentTarget.setPointerCapture(e.pointerId);
    seekTo(pct(e.clientX, rect) * duration);
  };
  const handleBarMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const ratio = pct(e.clientX, rect);
    setHoverX(ratio);
    if (dragging && duration) seekTo(ratio * duration);
  };
  const handleBarUp = () => setDragging(false);

  const titleText = playing.meta.name;
  const episodeText = playing.episode ? `S${playing.episode.season} E${playing.episode.episode}${playing.episode.title ? ` · ${playing.episode.title}` : ''}` : '';

  return (
    <div
      ref={containerRef}
      className="fixed inset-0 z-[60] select-none bg-black text-white"
      onMouseMove={resetHideTimer}
      onClick={(e) => { if (e.target === containerRef.current) setMenu(null); }}
    >
      <video
        ref={videoRef}
        className="absolute inset-0 h-full w-full bg-black object-contain"
        playsInline
        onClick={togglePlay}
        onDoubleClick={() => { void toggleFullscreen(); }}
        onPlay={() => { setIsPlaying(true); setEnded(false); resetHideTimer(); }}
        onPause={() => { setIsPlaying(false); setControlsVisible(true); saveNow(); }}
        onTimeUpdate={(e) => setCurrentTime(e.currentTarget.currentTime)}
        onLoadedMetadata={(e) => setDuration(e.currentTarget.duration || 0)}
        onProgress={(e) => {
          const v = e.currentTarget;
          try { if (v.buffered.length) setBuffered(v.buffered.end(v.buffered.length - 1) / (v.duration || 1)); } catch { /* ignore */ }
        }}
        onWaiting={() => { if (!ended) setPreparing(true); }}
        onPlaying={() => { setPreparing(false); setIsPlaying(true); }}
        onCanPlay={() => setPreparing(false)}
        onEnded={onEnded}
        onError={onVideoError}
        onVolumeChange={(e) => { setVolume(e.currentTarget.volume); setMuted(e.currentTarget.muted); }}
      />

      {/* Subtitles */}
      {activeCue && (
        <div className="pointer-events-none absolute inset-x-0 bottom-[116px] z-20 flex justify-center px-6">
          <span className="max-w-[min(900px,92vw)] whitespace-pre-line text-center text-[clamp(1.05rem,2.3vw,1.75rem)] font-semibold leading-snug text-white" style={{ textShadow: '0 2px 5px rgba(0,0,0,0.95), 0 0 12px rgba(0,0,0,0.85)' }}>
            {activeCue}
          </span>
        </div>
      )}

      {/* Top bar */}
      <div className={clsx('absolute inset-x-0 top-0 z-30 flex items-start justify-between gap-3 bg-gradient-to-b from-black/80 via-black/35 to-transparent px-3 pb-12 pt-3 transition-opacity duration-200 sm:px-5', controlsVisible || menu ? 'opacity-100' : 'pointer-events-none opacity-0')}>
        <div className="flex min-w-0 items-center gap-2.5 sm:gap-3">
          <button type="button" onClick={goBack} aria-label="Back" className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-white transition hover:bg-white/15">
            <ArrowLeft size={21} />
          </button>
          <div className="min-w-0">
            <p className="truncate text-[0.95rem] font-medium text-white sm:text-[1rem]">{titleText}</p>
            {episodeText && <p className="mt-0.5 truncate text-[0.76rem] text-white/65">{episodeText}</p>}
          </div>
        </div>
        <div className="relative flex shrink-0 items-center gap-2">
          <button
            type="button"
            onClick={() => setMenu(menu === 'speed' ? null : 'speed')}
            className={clsx('h-9 min-w-[50px] rounded-[6px] px-3 text-[0.84rem] font-semibold transition', menu === 'speed' ? 'bg-white text-black' : 'bg-white/[0.14] text-white hover:bg-white/25')}
            title="Playback speed"
          >
            {speed === 1 ? '1×' : `${speed}×`}
          </button>
          <button
            type="button"
            onClick={() => setMenu(menu === 'cc' ? null : 'cc')}
            className={clsx('flex h-9 items-center gap-1.5 rounded-[6px] px-3 text-[0.84rem] font-semibold transition', menu === 'cc' ? 'bg-white text-black' : activeSub ? 'bg-accent text-white' : 'bg-white/[0.14] text-white hover:bg-white/25')}
            title="Subtitles"
          >
            <Captions size={16} /> {activeSub ? subLabel : 'CC'}
          </button>

          {menu === 'speed' && (
            <div className="absolute right-[110px] top-11 z-40 max-h-[290px] w-[120px] animate-slideDown overflow-y-auto rounded-[8px] border border-white/10 bg-[#161616]/95 p-1 shadow-card scrollbar-thin">
              {SPEEDS.map((s) => (
                <button
                  key={s}
                  type="button"
                  onClick={() => changeSpeed(s)}
                  className={clsx('flex w-full items-center justify-between rounded-[5px] px-3 py-1.5 text-left text-[0.84rem]', speed === s ? 'bg-accent text-white' : 'text-copy hover:bg-white/10')}
                >
                  {s}× {speed === s && <span>✓</span>}
                </button>
              ))}
            </div>
          )}

          {menu === 'cc' && (
            <div className="absolute right-0 top-11 z-40 w-[260px] animate-slideDown rounded-[8px] border border-white/10 bg-[#161616]/95 p-2 shadow-card">
              <p className="label px-2 pb-1.5 pt-1">Subtitles</p>
              <div className="max-h-[220px] overflow-y-auto scrollbar-thin">
                <button
                  type="button"
                  onClick={() => { void pickSubtitle(null); }}
                  className={clsx('flex w-full items-center justify-between rounded-[5px] px-2.5 py-1.5 text-left text-[0.84rem]', !activeSub ? 'bg-white/15 text-white' : 'text-copy hover:bg-white/10')}
                >
                  Off {!activeSub && <span>✓</span>}
                </button>
                {subsLoading && <p className="px-2.5 py-2 text-[0.8rem] text-dim">Searching subtitle add-ons…</p>}
                {!subsLoading && subs.length === 0 && <p className="px-2.5 py-2 text-[0.78rem] leading-snug text-dim">No subtitle tracks. Install a subtitles add-on (e.g. OpenSubtitles v3).</p>}
                {subs.map((s) => (
                  <button
                    key={s.id}
                    type="button"
                    onClick={() => { void pickSubtitle(s); }}
                    className={clsx('flex w-full items-center justify-between gap-2 rounded-[5px] px-2.5 py-1.5 text-left text-[0.82rem]', activeSub?.id === s.id ? 'bg-white/15 text-white' : 'text-copy hover:bg-white/10')}
                  >
                    <span className="truncate">{s.lang.toUpperCase()} <span className="text-dim">· {s.addonName}</span></span>
                    {activeSub?.id === s.id && <span>✓</span>}
                  </button>
                ))}
              </div>
              {activeSub && (
                <div className="mt-2 border-t border-white/10 px-1.5 pt-2">
                  <p className="label mb-1.5">Sync offset</p>
                  <div className="flex items-center gap-1.5">
                    {[-0.5, -0.1, 0.1, 0.5].map((d) => (
                      <button key={d} type="button" onClick={() => setSubOffset((o) => Number((o + d).toFixed(2)))} className="flex-1 rounded-[4px] bg-white/10 py-1 text-[0.74rem] font-medium text-white hover:bg-white/20">
                        {d > 0 ? '+' : ''}{d}s
                      </button>
                    ))}
                  </div>
                  <div className="mt-1.5 flex items-center justify-between text-[0.76rem] text-muted">
                    <span>Offset: {subOffset > 0 ? '+' : ''}{subOffset.toFixed(2)}s</span>
                    <button type="button" onClick={() => setSubOffset(0)} className="text-white/70 hover:text-white">Reset</button>
                  </div>
                </div>
              )}
            </div>
          )}
        </div>
      </div>

      {/* Preparing */}
      {preparing && !error && !ended && (
        <div className="pointer-events-none absolute inset-0 z-10 flex flex-col items-center justify-center gap-3">
          <Spinner size={34} className="text-white" />
          <p className="text-[0.9rem] text-white/80">Preparing stream…</p>
        </div>
      )}

      {/* Autoplay blocked / paused start */}
      {!isPlaying && !preparing && !error && !ended && (
        <button type="button" onClick={togglePlay} aria-label="Play" className="absolute inset-0 z-10 flex items-center justify-center">
          <span className="flex h-20 w-20 items-center justify-center rounded-full bg-black/60 text-white backdrop-blur transition hover:bg-black/80">
            <Play size={36} fill="currentColor" className="ml-1" />
          </span>
        </button>
      )}

      {/* Resume toast */}
      {resumeHint && !ended && (
        <div className="absolute left-4 top-[74px] z-20 rounded-[6px] bg-black/70 px-3 py-1.5 text-[0.78rem] text-white/85 animate-fadeIn">{resumeHint}</div>
      )}

      {/* Error overlay */}
      {error && (
        <div className="absolute inset-0 z-30 flex items-center justify-center bg-black/80 px-5">
          <div className="w-full max-w-[480px] animate-riseIn rounded-[12px] border border-white/10 bg-[#1a1a1a] p-6 text-center">
            <h2 className="text-[1.2rem] font-semibold text-white">Playback failed</h2>
            <p className="mt-2 text-[0.88rem] leading-relaxed text-muted">{error}</p>
            <p className="mt-2 text-[0.78rem] text-dim">Source: {playing.addonName} · {playing.stream.url?.slice(0, 80)}</p>
            <div className="mt-5 flex justify-center gap-2">
              <button type="button" onClick={() => { setError(null); setRetryTick((t) => t + 1); }} className="btn-primary px-5">Retry</button>
              <button type="button" onClick={goBack} className="btn-ghost px-5">Back to browse</button>
            </div>
          </div>
        </div>
      )}

      {/* Ended overlay */}
      {ended && (
        <div className="absolute inset-0 z-30 flex items-center justify-center bg-black/78 px-5">
          <div className="w-full max-w-[520px] animate-riseIn rounded-[12px] border border-white/10 bg-[#181818] p-6 text-center">
            {nextVideo && settings.autoplayNext && !nextError && countdown !== null ? (
              <>
                <p className="label">Up next</p>
                <h2 className="mt-1.5 font-display text-[1.6rem] leading-tight text-white">S{nextVideo.season} E{nextVideo.episode}{nextVideo.title ? ` · ${nextVideo.title}` : ''}</h2>
                <p className="mt-2 text-[0.9rem] text-muted">Starting in {countdown} second{countdown === 1 ? '' : 's'}…</p>
                <div className="mt-4 h-1 overflow-hidden rounded-full bg-white/15">
                  <div className="h-full bg-accent transition-all duration-1000 ease-linear" style={{ width: `${((5 - countdown) / 5) * 100}%` }} />
                </div>
                <div className="mt-5 flex justify-center gap-2">
                  <button type="button" onClick={() => { setCountdown(0); }} className="btn-primary px-5">Play now</button>
                  <button type="button" onClick={() => { setCountdown(null); setNextVideo(null); }} className="btn-ghost px-5">Cancel</button>
                </div>
              </>
            ) : (
              <>
                <h2 className="font-display text-[1.5rem] text-white">You finished {titleText}</h2>
                {nextError && <p className="mt-2 text-[0.86rem] text-muted">{nextError}</p>}
                <div className="mt-5 flex flex-wrap justify-center gap-2">
                  <button type="button" onClick={() => { const v = videoRef.current; if (v) { v.currentTime = 0; setEnded(false); v.play().catch(() => undefined); } }} className="btn-primary px-5">
                    <RotateCcw size={15} /> Replay
                  </button>
                  <button type="button" onClick={goBack} className="btn-ghost px-5">Back to browse</button>
                </div>
              </>
            )}
          </div>
        </div>
      )}

      {/* Stats mini-window */}
      {statsVisible && !error && (
        <div className="pointer-events-none absolute bottom-[108px] left-4 z-30 w-[236px] rounded-[8px] border border-white/10 bg-[#141414]/92 p-3 text-[0.74rem] shadow-card backdrop-blur sm:left-6">
          <p className="mb-2 flex items-center gap-1.5 font-semibold text-white"><span className="h-1.5 w-1.5 rounded-full bg-accent" /> STREAM STATS</p>
          <StatRow label="Source" value={playing.addonName} />
          <StatRow label="Seeders" value={playing.parsed.kind === 'torrent' ? (playing.parsed.seeders !== undefined ? String(playing.parsed.seeders) : '—') : 'Direct stream'} />
          <StatRow label="Size" value={playing.parsed.size || '—'} />
          <StatRow label="Speed" value={stats.speed} />
          <StatRow label="Video" value={stats.video} />
          <StatRow label="Position" value={`${fmtTime(currentTime)} / ${fmtTime(duration)}`} />
          <StatRow label="Subtitle" value={activeSub ? `${activeSub.lang.toUpperCase()}${subOffset ? ` (${subOffset > 0 ? '+' : ''}${subOffset}s)` : ''}` : 'Off'} />
        </div>
      )}

      {/* Bottom controls */}
      <div className={clsx('absolute inset-x-0 bottom-0 z-30 bg-gradient-to-t from-black/90 via-black/55 to-transparent px-3 pb-3 pt-14 transition-opacity duration-200 sm:px-5 sm:pb-4', controlsVisible || menu || !isPlaying ? 'opacity-100' : 'pointer-events-none opacity-0')}>
        {/* Progress bar */}
        <div
          className="group/bar relative -mx-1 flex h-6 cursor-pointer items-center px-1"
          onPointerDown={handleBarDown}
          onPointerMove={handleBarMove}
          onPointerUp={handleBarUp}
          onPointerCancel={handleBarUp}
          onPointerLeave={() => { setHoverX(null); }}
        >
          <div className="relative h-[4px] w-full rounded-full bg-white/25 transition-all group-hover/bar:h-[6px]">
            <div className="absolute inset-y-0 left-0 rounded-full bg-white/35" style={{ width: `${Math.min(100, buffered * 100)}%` }} />
            <div className="absolute inset-y-0 left-0 rounded-full bg-accent" style={{ width: `${barRatio * 100}%` }} />
            <div className="absolute top-1/2 h-[12px] w-[12px] -translate-x-1/2 -translate-y-1/2 rounded-full bg-accent opacity-0 shadow transition-opacity group-hover/bar:opacity-100" style={{ left: `${barRatio * 100}%` }} />
          </div>
          {hoverX !== null && duration > 0 && (
            <div className="pointer-events-none absolute -top-8 z-10 -translate-x-1/2 rounded-[4px] bg-black/85 px-2 py-1 text-[0.72rem] font-medium text-white" style={{ left: `${hoverX * 100}%` }}>
              {fmtTime(hoverX * duration)}
            </div>
          )}
        </div>

        <div className="mt-1 flex items-center justify-between gap-3">
          <div className="flex items-center gap-1 sm:gap-2">
            <button type="button" onClick={() => seekBy(-settings.skipBack)} className="relative flex h-10 w-10 items-center justify-center rounded-full text-white transition hover:bg-white/15" aria-label={`Skip back ${settings.skipBack} seconds`} title={`Back ${settings.skipBack}s (←)`}>
              <SkipBack size={22} />
              <span className="absolute bottom-0.5 text-[0.55rem] font-bold">{settings.skipBack}</span>
            </button>
            <button type="button" onClick={togglePlay} className="flex h-11 w-11 items-center justify-center rounded-full text-white transition hover:bg-white/15" aria-label={isPlaying ? 'Pause' : 'Play'}>
              {isPlaying ? <Pause size={24} fill="currentColor" /> : <Play size={24} fill="currentColor" className="ml-0.5" />}
            </button>
            <button type="button" onClick={() => seekBy(settings.skipForward)} className="relative flex h-10 w-10 items-center justify-center rounded-full text-white transition hover:bg-white/15" aria-label={`Skip forward ${settings.skipForward} seconds`} title={`Forward ${settings.skipForward}s (→)`}>
              <SkipForward size={22} />
              <span className="absolute bottom-0.5 text-[0.55rem] font-bold">{settings.skipForward}</span>
            </button>
            <button type="button" onClick={() => seekBy(-settings.longSkip)} className="hidden h-10 w-10 items-center justify-center rounded-full text-white/80 transition hover:bg-white/15 hover:text-white sm:flex" title={`Long skip back ${settings.longSkip}s (J)`} aria-label="Long skip back">
              <RotateCcw size={19} />
            </button>
            <button type="button" onClick={() => seekBy(settings.longSkip)} className="hidden h-10 w-10 items-center justify-center rounded-full text-white/80 transition hover:bg-white/15 hover:text-white sm:flex" title={`Long skip forward ${settings.longSkip}s (L)`} aria-label="Long skip forward">
              <RotateCw size={19} />
            </button>
            <div className="ml-1 flex items-center gap-2">
              <button type="button" onClick={toggleMute} className="flex h-9 w-9 items-center justify-center rounded-full text-white transition hover:bg-white/15" aria-label={muted ? 'Unmute' : 'Mute'}>
                {muted || volume === 0 ? <VolumeX size={19} /> : <Volume2 size={19} />}
              </button>
              <input
                type="range"
                min={0}
                max={1}
                step={0.01}
                value={muted ? 0 : volume}
                onChange={(e) => changeVolume(Number(e.target.value))}
                className="lf-range hidden w-[84px] md:block"
                aria-label="Volume"
              />
              <span className="hidden w-9 text-[0.78rem] text-white/75 lg:inline">{Math.round((muted ? 0 : volume) * 100)}%</span>
            </div>
            <button
              type="button"
              onMouseEnter={() => setStatsHover(true)}
              onMouseLeave={() => setStatsHover(false)}
              onClick={() => {
                setStatsPinned(true);
                if (pinTimer.current) window.clearTimeout(pinTimer.current);
                pinTimer.current = window.setTimeout(() => setStatsPinned(false), 5000);
              }}
              className="ml-1 hidden h-9 rounded-[6px] bg-white/10 px-3 text-[0.78rem] font-semibold text-white transition hover:bg-white/20 sm:block"
            >
              Stats
            </button>
          </div>

          <div className="flex items-center gap-2 sm:gap-3">
            <span className="hidden max-w-[200px] truncate rounded-[5px] border border-white/12 bg-white/[0.06] px-2.5 py-1.5 text-[0.72rem] text-white/80 md:inline" title={`${playing.addonName} · ${playing.parsed.quality || 'source'}`}>
              {playing.addonName}{playing.parsed.quality ? ` · ${playing.parsed.quality}` : ''}
            </span>
            <button type="button" onClick={() => { void toggleFullscreen(); }} className="flex h-10 w-10 items-center justify-center rounded-full text-white transition hover:bg-white/15" aria-label="Toggle fullscreen">
              {isFullscreen ? <Minimize size={20} /> : <Maximize size={20} />}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

function StatRow({ label, value }: { label: string; value: string }) {
  return (
    <p className="flex justify-between gap-3 py-[3px] leading-snug">
      <span className="shrink-0 text-white/45">{label}</span>
      <span className="truncate text-right text-white/90" title={value}>{value}</span>
    </p>
  );
}
