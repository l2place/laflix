import type { ReactNode } from 'react';
import {
  AlertTriangle,
  ArrowLeft,
  CheckCircle2,
  Clapperboard,
  Compass,
  Layers,
  Loader2,
  RotateCcw,
  Settings,
  SkipForward,
} from 'lucide-react';
import type { NextEpisodeRef, PlaybackSessionInfo, PlayerState } from '@/types/api';
import { Button } from '@/components/ui/Button';
import { episodeLabel } from '@/components/details/episodeUtils';

function Code({ children }: { children: ReactNode }) {
  return (
    <code className="rounded bg-white/[0.07] px-1.5 py-0.5 font-mono text-[0.72rem] text-white/90">
      {children}
    </code>
  );
}

function Step({ n, children }: { n: number; children: ReactNode }) {
  return (
    <li className="flex items-start gap-3">
      <span className="mt-0.5 inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-full border border-white/10 bg-white/[0.05] text-[0.7rem] font-bold text-white">
        {n}
      </span>
      <span className="min-w-0 text-sm leading-relaxed text-copy-secondary">{children}</span>
    </li>
  );
}

export function PlayerLoadingOverlay({ providerName }: { providerName?: string | null }) {
  return (
    <div
      className="pointer-events-none absolute inset-0 z-20 flex items-center justify-center"
      role="status"
      aria-live="polite"
    >
      <div className="flex flex-col items-center gap-3.5 rounded-2xl border border-white/[0.07] bg-black/45 px-7 py-6 text-center backdrop-blur-md">
        <div className="relative flex h-12 w-12 items-center justify-center">
          <span className="absolute inset-0 rounded-full border-2 border-white/10" aria-hidden />
          <Loader2 className="h-6 w-6 animate-spin text-brand" aria-hidden />
        </div>
        <div>
          <p className="text-sm font-semibold text-white">Preparing stream…</p>
          {providerName ? (
            <p className="mt-1 text-xs text-copy-secondary">via {providerName}</p>
          ) : null}
        </div>
      </div>
    </div>
  );
}

export function PlayerErrorOverlay({
  message,
  onBack,
  onTryAnother,
}: {
  message: string;
  onBack: () => void;
  onTryAnother: () => void;
}) {
  return (
    <div className="pointer-events-none absolute inset-0 z-20 flex items-center justify-center px-4">
      <div
        role="alert"
        className="pointer-events-auto w-full max-w-md rounded-2xl border border-brand/25 bg-[#120b0c]/90 p-6 text-center shadow-lift backdrop-blur-xl"
      >
        <div className="mx-auto flex h-12 w-12 items-center justify-center rounded-full bg-brand/15 text-[#ff6b72]">
          <AlertTriangle className="h-5 w-5" aria-hidden />
        </div>
        <h2 className="mt-4 font-display text-xl font-bold tracking-[-0.01em] text-white">
          Playback couldn&apos;t start
        </h2>
        <p className="mt-2 break-words text-sm leading-relaxed text-copy-secondary">{message}</p>
        <div className="mt-6 flex flex-col-reverse gap-2.5 sm:flex-row sm:justify-center">
          <Button
            variant="primary"
            icon={<Layers className="h-4 w-4" aria-hidden />}
            onClick={onTryAnother}
          >
            Try different source
          </Button>
          <Button
            variant="secondary"
            icon={<ArrowLeft className="h-4 w-4" aria-hidden />}
            onClick={onBack}
          >
            Back
          </Button>
        </div>
      </div>
    </div>
  );
}

export function PlayerEndedOverlay({
  title,
  episodeText,
  next,
  replaying,
  nextPending,
  onReplay,
  onNext,
}: {
  title: string;
  episodeText: string | null;
  next: NextEpisodeRef | null;
  replaying: boolean;
  nextPending: boolean;
  onReplay: () => void;
  onNext: () => void;
}) {
  return (
    <div className="absolute inset-0 z-20 flex items-center justify-center bg-black/55 px-4 backdrop-blur-[2px]">
      <div className="w-full max-w-md rounded-2xl border border-white/[0.08] bg-[#101010]/85 p-6 text-center shadow-lift backdrop-blur-xl">
        <div className="mx-auto flex h-12 w-12 items-center justify-center rounded-full bg-white/[0.06] text-white">
          <CheckCircle2 className="h-6 w-6" aria-hidden />
        </div>
        <p className="eyebrow mt-4">Finished</p>
        <h2 className="mt-1 line-clamp-2 font-display text-xl font-bold tracking-[-0.01em] text-white sm:text-2xl">
          {title}
        </h2>
        {episodeText ? <p className="mt-1 text-sm text-copy-secondary">{episodeText}</p> : null}
        {next ? (
          <p className="mt-3 text-xs text-copy-muted">
            Up next: <span className="font-medium text-white/85">{next.title}</span>
          </p>
        ) : null}
        <div className="mt-6 flex flex-col-reverse items-stretch justify-center gap-2.5 sm:flex-row">
          <Button
            variant="secondary"
            icon={<RotateCcw className="h-4 w-4" aria-hidden />}
            loading={replaying}
            onClick={onReplay}
          >
            Replay
          </Button>
          {next ? (
            <Button
              variant="primary"
              icon={<SkipForward className="h-4 w-4" aria-hidden />}
              loading={nextPending}
              onClick={onNext}
            >
              Next episode
            </Button>
          ) : null}
        </div>
      </div>
    </div>
  );
}

export function EngineMissingPanel({
  state,
  session,
  onOpenSettings,
  onBack,
}: {
  state: PlayerState;
  session: PlaybackSessionInfo | null;
  onOpenSettings: () => void;
  onBack: () => void;
}) {
  const episodeText = session
    ? episodeLabel(session.season, session.episode, session.episodeTitle)
    : null;

  return (
    <div className="absolute inset-0 z-20 overflow-y-auto">
      <div className="pointer-events-none absolute inset-0" aria-hidden="true">
        <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_top,rgba(229,9,20,0.14),transparent_55%)]" />
        <div className="absolute left-1/2 top-1/2 h-[460px] w-[720px] max-w-[120vw] -translate-x-1/2 -translate-y-1/2 rounded-full bg-brand/[0.1] blur-[130px]" />
        <div className="grain absolute inset-0 opacity-60" />
      </div>

      <div className="relative flex min-h-full items-center justify-center px-4 py-10 sm:px-6">
        <div className="w-full max-w-2xl">
          {session ? (
            <p className="mb-4 text-center text-xs text-copy-secondary sm:text-sm">
              Session waiting: <span className="font-medium text-white">{session.title}</span>
              {episodeText ? <span className="text-copy-muted"> · {episodeText}</span> : null}
            </p>
          ) : null}

          <div className="glass-panel rounded-2xl p-6 shadow-lift sm:p-9">
            <div className="flex flex-col items-center gap-4 text-center sm:flex-row sm:items-center sm:gap-5 sm:text-left">
              <div className="flex h-16 w-16 shrink-0 items-center justify-center rounded-2xl border border-white/10 bg-white/[0.04] shadow-card">
                <svg viewBox="0 0 48 48" className="h-9 w-9" aria-hidden="true">
                  <rect
                    x="4"
                    y="9"
                    width="40"
                    height="30"
                    rx="7"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="2.5"
                    className="text-white/60"
                  />
                  <path d="M20 17.5v13l11-6.5-11-6.5Z" className="fill-brand" />
                </svg>
              </div>
              <div className="min-w-0">
                <p className="eyebrow">Playback engine</p>
                <h1 className="mt-1 font-display text-2xl font-extrabold leading-tight tracking-[-0.02em] text-white sm:text-[1.9rem]">
                  mpv playback engine not installed
                </h1>
              </div>
            </div>

            <p className="mt-4 text-sm leading-relaxed text-copy-secondary">
              LAFLIX hands every stream to <span className="font-medium text-white">mpv</span>, the
              open-source media player, and drives it over its local IPC socket. Playback cannot
              start until an mpv binary is available on this machine.
            </p>

            <div className="mt-5 grid gap-2 rounded-xl border border-white/[0.07] bg-black/30 px-4 py-3 text-left text-xs">
              <div className="flex items-start justify-between gap-4">
                <span className="text-copy-muted">Engine status</span>
                <span className="font-semibold text-[#ff8b90]">Not available</span>
              </div>
              <div className="flex items-start justify-between gap-4">
                <span className="shrink-0 text-copy-muted">Binary</span>
                <span className="min-w-0 break-all text-right font-mono text-[0.7rem] text-copy-secondary">
                  {state.enginePath ?? 'Not found on PATH or in LAFLIX_MPV_PATH'}
                </span>
              </div>
              {state.engineVersion ? (
                <div className="flex items-start justify-between gap-4">
                  <span className="text-copy-muted">Version</span>
                  <span className="font-mono text-[0.7rem] text-copy-secondary">
                    {state.engineVersion}
                  </span>
                </div>
              ) : null}
            </div>

            <ol className="mt-6 space-y-3.5">
              <Step n={1}>
                Install <span className="font-medium text-white">mpv 0.37 or newer</span>:{' '}
                <Code>winget install mpv</Code> on Windows, <Code>brew install mpv</Code> on macOS,
                or your distribution&apos;s <Code>mpv</Code> package on Linux.
              </Step>
              <Step n={2}>
                Or set the <Code>LAFLIX_MPV_PATH</Code> environment variable to the full path of
                the mpv executable — supported on Windows, macOS and Linux.
              </Step>
              <Step n={3}>
                Restart LAFLIX, then confirm the engine reads available in{' '}
                <span className="font-medium text-white">Settings → Playback</span>.
              </Step>
            </ol>

            <div className="mt-7 flex flex-col-reverse gap-2.5 sm:flex-row sm:items-center">
              <Button
                variant="primary"
                size="lg"
                icon={<Settings className="h-4 w-4" aria-hidden />}
                onClick={onOpenSettings}
              >
                Open Playback Settings
              </Button>
              <Button
                variant="secondary"
                size="lg"
                icon={<ArrowLeft className="h-4 w-4" aria-hidden />}
                onClick={onBack}
              >
                Back
              </Button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

export function PlayerEmptyState({
  engineLabel,
  loading,
  onBrowse,
  onHome,
  onBack,
}: {
  engineLabel: string | null;
  loading: boolean;
  onBrowse: () => void;
  onHome: () => void;
  onBack: () => void;
}) {
  return (
    <div className="absolute inset-0 z-20 flex items-center justify-center overflow-y-auto px-4 py-10 sm:px-6">
      <div className="pointer-events-none absolute inset-0" aria-hidden="true">
        <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_center,rgba(255,255,255,0.045),transparent_60%)]" />
        <div className="grain absolute inset-0 opacity-50" />
      </div>

      <div className="relative w-full max-w-lg text-center">
        <div className="mx-auto flex h-16 w-16 items-center justify-center rounded-2xl border border-white/10 bg-white/[0.04] text-white/80">
          {loading ? (
            <Loader2 className="h-7 w-7 animate-spin text-brand" aria-hidden />
          ) : (
            <Clapperboard className="h-7 w-7" aria-hidden />
          )}
        </div>
        <h1 className="mt-5 font-display text-2xl font-extrabold tracking-[-0.02em] text-white sm:text-3xl">
          {loading ? 'Preparing stream…' : 'Nothing is playing'}
        </h1>
        <p className="mx-auto mt-2.5 max-w-md text-sm leading-relaxed text-copy-secondary">
          {loading
            ? 'Waiting for the playback engine to start the session.'
            : 'Start a movie or an episode from any details page — pick a source and it will open here with playback controls.'}
        </p>
        {engineLabel ? (
          <p className="mt-4 inline-flex items-center gap-2 rounded-full border border-white/10 bg-white/[0.04] px-3 py-1.5 text-xs text-copy-secondary">
            <span className="h-1.5 w-1.5 rounded-full bg-success" aria-hidden />
            Engine ready · <span className="font-medium text-white/90">{engineLabel}</span>
          </p>
        ) : null}
        <div className="mt-7 flex flex-wrap items-center justify-center gap-2.5">
          <Button
            variant="primary"
            size="lg"
            icon={<Compass className="h-4 w-4" aria-hidden />}
            onClick={onBrowse}
          >
            Browse Discover
          </Button>
          <Button variant="secondary" size="lg" onClick={onHome}>
            Home
          </Button>
          <Button
            variant="ghost"
            size="lg"
            icon={<ArrowLeft className="h-4 w-4" aria-hidden />}
            onClick={onBack}
          >
            Back
          </Button>
        </div>
      </div>
    </div>
  );
}
