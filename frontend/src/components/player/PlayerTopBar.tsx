import { Link } from 'react-router-dom';
import { motion } from 'framer-motion';
import { Activity, ArrowLeft, Info, Maximize, Minimize } from 'lucide-react';
import type { PlaybackSessionInfo, PlayerState } from '@/types/api';
import { cn, SOURCE_TYPE_LABEL } from '@/lib/utils';
import { episodeLabel } from '@/components/details/episodeUtils';

const TOP_BUTTON =
  'inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-full border border-white/10 bg-black/30 text-white/90 backdrop-blur transition-colors hover:border-white/25 hover:bg-white/15 hover:text-white';

export function PlayerTopBar({
  state,
  session,
  visible,
  onBack,
  onOpenDetails,
  showStats,
  onToggleStats,
  onToggleFullscreen,
  onHoverChange,
  onInteraction,
}: {
  state: PlayerState;
  session: PlaybackSessionInfo;
  visible: boolean;
  onBack: () => void;
  onOpenDetails: () => void;
  showStats: boolean;
  onToggleStats: () => void;
  onToggleFullscreen: () => void;
  onHoverChange: (hovering: boolean) => void;
  onInteraction: () => void;
}) {
  const episodeText = episodeLabel(session.season, session.episode, session.episodeTitle);
  const detailsHref = `/details/${encodeURIComponent(session.mediaType)}/${encodeURIComponent(session.mediaId)}`;

  return (
    <motion.header
      className={cn('absolute inset-x-0 top-0 z-30', !visible && 'pointer-events-none')}
      initial={false}
      animate={{ opacity: visible ? 1 : 0, y: visible ? 0 : -14 }}
      transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
      onMouseEnter={() => onHoverChange(true)}
      onMouseLeave={() => onHoverChange(false)}
      onFocusCapture={() => onHoverChange(true)}
      onBlurCapture={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
          onHoverChange(false);
        }
      }}
    >
      <div className="safe-bottom bg-gradient-to-b from-black/95 via-black/55 to-transparent px-4 pb-14 pt-3 sm:px-6 sm:pt-4 lg:px-8">
        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={() => {
              onInteraction();
              onBack();
            }}
            aria-label="Stop playback and go back"
            title="Stop and go back"
            className={TOP_BUTTON}
          >
            <ArrowLeft className="h-[19px] w-[19px]" aria-hidden />
          </button>

          <div className="min-w-0 flex-1">
            <h1 className="line-clamp-1 font-display text-[1.02rem] font-bold tracking-[-0.01em] text-white sm:text-xl">
              {session.title}
            </h1>
            <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-[0.72rem] text-white/70 sm:text-xs">
              {episodeText ? <span className="truncate">{episodeText}</span> : null}
              <span className="inline-flex max-w-full items-center gap-1.5 truncate rounded-full border border-white/10 bg-white/[0.07] px-2.5 py-0.5 text-[0.68rem] text-white/80 backdrop-blur">
                <span className="truncate font-medium text-white/95">{session.providerName}</span>
                {session.quality ? (
                  <>
                    <span className="text-white/30" aria-hidden>
                      ·
                    </span>
                    <span className="shrink-0">{session.quality}</span>
                  </>
                ) : null}
                <span className="text-white/30" aria-hidden>
                  ·
                </span>
                <span className="shrink-0">{SOURCE_TYPE_LABEL[session.sourceType] ?? session.sourceType}</span>
              </span>
            </div>
          </div>

          <div className="flex shrink-0 items-center gap-1 sm:gap-1.5">
            <Link
              to={detailsHref}
              onClick={() => {
                onInteraction();
                onOpenDetails();
              }}
              data-focusable="true"
              aria-label="Open title details"
              title="Open title details"
              className={TOP_BUTTON}
            >
              <Info className="h-[19px] w-[19px]" aria-hidden />
            </Link>
            <button
              type="button"
              aria-label="Playback stats (s)"
              title="Playback stats (s)"
              aria-pressed={showStats}
              onClick={() => {
                onInteraction();
                onToggleStats();
              }}
              className={cn(TOP_BUTTON, showStats && 'border-white/30 bg-white/20 text-white')}
            >
              <Activity className="h-[19px] w-[19px]" aria-hidden />
            </button>
            <button
              type="button"
              aria-label={state.fullscreen ? 'Exit fullscreen (f)' : 'Fullscreen (f)'}
              title={state.fullscreen ? 'Exit fullscreen (f)' : 'Fullscreen (f)'}
              aria-pressed={state.fullscreen}
              onClick={() => {
                onInteraction();
                onToggleFullscreen();
              }}
              className={cn(TOP_BUTTON, state.fullscreen && 'border-white/30 bg-white/20 text-white')}
            >
              {state.fullscreen ? (
                <Minimize className="h-[19px] w-[19px]" aria-hidden />
              ) : (
                <Maximize className="h-[19px] w-[19px]" aria-hidden />
              )}
            </button>
          </div>
        </div>
      </div>
    </motion.header>
  );
}
