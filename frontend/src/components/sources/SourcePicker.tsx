import { useCallback, useEffect, useMemo, useRef, useState, type ChangeEvent } from 'react';
import { useNavigate } from 'react-router-dom';
import { useQuery } from '@tanstack/react-query';
import {
  AlertTriangle,
  ArrowUpDown,
  ListFilter,
  Loader2,
  Puzzle,
  RefreshCw,
  SearchX,
  Server,
  X,
} from 'lucide-react';
import type { MetaDetail, PlaybackProgress, StreamCandidate, Video } from '@/types/api';
import { api, errorMessage } from '@/lib/api';
import { formatSeconds, mediaYear } from '@/lib/utils';
import { Modal } from '@/components/ui/Modal';
import { Button } from '@/components/ui/Button';
import { Toggle } from '@/components/ui/Toggle';
import { SelectInput } from '@/components/ui/Field';
import { EmptyState, ErrorState, InlineNotice, Skeleton } from '@/components/ui/States';
import { useSettings } from '@/hooks/useSettings';
import { useStartPlayback, type PlayStartResult } from '@/hooks/usePlayer';
import { SourceCard } from './SourceCard';
import { episodeLabel, mediaTypeLabel } from '@/components/details/episodeUtils';
import {
  SOURCE_SORT_LABEL,
  SOURCE_SORT_OPTIONS,
  buildPlayRequest,
  filterAndSortSources,
  isMpvEngineError,
  pickRecommendedSource,
  qualityText,
  resumePositionFor,
  uniqueQualities,
  type SourceSort,
} from './sourceUtils';

export interface SourcePickerProps {
  open: boolean;
  onClose: () => void;
  media: MetaDetail;
  episode: Video | null;
  autoStart: boolean;
  /** Saved progress for this title (already fetched by DetailsPage). */
  progress: PlaybackProgress | null;
  /** True while the progress query has not settled yet. */
  progressPending?: boolean;
  onPlayed?: (result: PlayStartResult) => void;
}

function SourceRowSkeleton() {
  return (
    <div className="flex gap-4 rounded-xl border border-white/[0.06] bg-white/[0.02] p-4">
      <div className="min-w-0 flex-1 space-y-2.5">
        <div className="flex gap-2">
          <Skeleton className="h-5 w-20" />
          <Skeleton className="h-5 w-24" />
        </div>
        <Skeleton className="h-4 w-3/4" />
        <Skeleton className="h-3 w-1/2" />
        <div className="flex gap-1.5">
          <Skeleton className="h-5 w-12" />
          <Skeleton className="h-5 w-16" />
          <Skeleton className="h-5 w-14" />
        </div>
      </div>
      <div className="flex w-[110px] shrink-0 flex-col items-end justify-between">
        <Skeleton className="h-3 w-20" />
        <Skeleton className="h-9 w-24 rounded-md" />
      </div>
    </div>
  );
}

/**
 * Source selection modal: queries every stream provider for the title/episode,
 * shows scored sources with availability + compatibility, handles resume, and
 * starts playback through `POST /api/play` (with optional auto-selection of the
 * best playable match).
 */
export function SourcePicker({
  open,
  onClose,
  media,
  episode,
  autoStart,
  progress,
  progressPending = false,
  onPlayed,
}: SourcePickerProps) {
  const navigate = useNavigate();
  const settingsQuery = useSettings();
  const settings = settingsQuery.data;

  const playMutation = useStartPlayback();
  const {
    mutate: mutatePlay,
    reset: resetPlay,
    isPending: playPending,
    variables: playVariables,
    error: playError,
  } = playMutation;

  const [qualityFilter, setQualityFilter] = useState('all');
  const [sort, setSort] = useState<SourceSort>('recommended');
  const [resumeOn, setResumeOn] = useState(true);
  const [autoStarting, setAutoStarting] = useState(false);

  const autoKeyRef = useRef<string | null>(null);
  const manualAttemptedRef = useRef(false);
  const requestSeqRef = useRef(0);

  const streamsQuery = useQuery({
    queryKey: ['streams', media.type, media.id, episode?.id ?? null],
    queryFn: () =>
      api.streams.get({
        type: media.type,
        id: media.id,
        season: episode?.season ?? null,
        episode: episode?.episode ?? null,
        episodeId: episode?.id ?? null,
        title: media.name,
        year: mediaYear(media),
      }),
    enabled: open,
    staleTime: 0,
    retry: false,
  });

  const allSources = useMemo(() => streamsQuery.data?.sources ?? [], [streamsQuery.data]);
  const warnings = streamsQuery.data?.warnings ?? [];
  const recommendedSource = useMemo(() => pickRecommendedSource(allSources), [allSources]);
  const qualities = useMemo(() => uniqueQualities(allSources), [allSources]);
  const visibleSources = useMemo(
    () => filterAndSortSources(allSources, { quality: qualityFilter, sort }),
    [allSources, qualityFilter, sort],
  );
  const providerCount = useMemo(
    () => new Set(allSources.map((source) => source.providerId)).size,
    [allSources],
  );

  const resumePosition = useMemo(() => resumePositionFor(progress, episode), [progress, episode]);
  const resumeBehavior = settings?.playback.resumeBehavior ?? 'ask';
  const canResume = resumePosition !== null && resumeBehavior !== 'never';
  const startSeconds = canResume && resumeOn ? (resumePosition ?? 0) : 0;

  const autoKey = `${media.type}:${media.id}:${episode?.id ?? 'movie'}`;

  const cancelPending = useCallback(() => {
    // Invalidate the in-flight start so a late response can never navigate,
    // then tell the backend to abort probing / torrent metadata immediately.
    requestSeqRef.current += 1;
    setAutoStarting(false);
    resetPlay();
    void api.webplayer.command({ action: 'cancelStart' }).catch(() => undefined);
    void api.player.command({ action: 'stop' }).catch(() => undefined);
  }, [resetPlay]);

  const startPlayback = useCallback(
    (source: StreamCandidate) => {
      const requestId = (requestSeqRef.current += 1);
      mutatePlay(
        {
          ...buildPlayRequest(media, episode, source, startSeconds),
          isCancelled: () => requestSeqRef.current !== requestId,
        },
        {
        onSuccess: (state) => {
          if (requestId !== requestSeqRef.current) {
            // Cancelled while the backend was already committing the session;
            // clean up the orphan so it does not play/download invisibly.
            if (state.mode === 'embedded') {
              void api.webplayer.command({ action: 'stop' }).catch(() => undefined);
            }
            return;
          }
          setAutoStarting(false);
          onPlayed?.(state);
          onClose();
          navigate('/player');
        },
        onError: () => {
          if (requestId !== requestSeqRef.current) return;
          setAutoStarting(false);
        },
      },
      );
    },
    [mutatePlay, media, episode, startSeconds, onPlayed, onClose, navigate],
  );

  // Cancel any in-flight start when the picker unmounts (route change).
  useEffect(() => {
    return () => {
      requestSeqRef.current += 1;
      void api.webplayer.command({ action: 'cancelStart' }).catch(() => undefined);
    };
  }, []);

  // Reset transient UI when the modal closes.
  useEffect(() => {
    if (open) return;
    autoKeyRef.current = null;
    manualAttemptedRef.current = false;
    requestSeqRef.current += 1;
    setAutoStarting(false);
    setQualityFilter('all');
    setSort('recommended');
    setResumeOn(true);
    resetPlay();
  }, [open, resetPlay]);

  // Re-arm the resume toggle whenever a different episode / position is shown.
  useEffect(() => {
    if (open) setResumeOn(true);
  }, [open, episode?.id, resumePosition]);

  // Drop a quality filter that no longer exists after a refresh.
  useEffect(() => {
    if (qualityFilter !== 'all' && streamsQuery.isSuccess && !qualities.includes(qualityFilter)) {
      setQualityFilter('all');
    }
  }, [qualityFilter, qualities, streamsQuery.isSuccess]);

  // Auto-select the best playable source once per (open, episode, query result).
  useEffect(() => {
    if (!open || !autoStart) return;
    if (!settings) return;
    if (!settings.streaming.autoSelectSource) return;
    if (progressPending) return;
    if (playPending) return;
    if (manualAttemptedRef.current) return;
    if (!streamsQuery.isSuccess || streamsQuery.isFetching) return;
    if (!recommendedSource) return;
    if (autoKeyRef.current === autoKey) return;
    autoKeyRef.current = autoKey;
    setAutoStarting(true);
    startPlayback(recommendedSource);
  }, [
    open,
    autoStart,
    settings,
    progressPending,
    playPending,
    streamsQuery.isSuccess,
    streamsQuery.isFetching,
    recommendedSource,
    autoKey,
    startPlayback,
  ]);

  const handleClose = useCallback(() => {
    if (playPending) cancelPending();
    onClose();
  }, [cancelPending, onClose, playPending]);

  const handleManualSelect = (source: StreamCandidate) => {
    if (playPending) return;
    manualAttemptedRef.current = true;
    setAutoStarting(false);
    resetPlay();
    startPlayback(source);
  };

  const subtitle = episode
    ? (episodeLabel(episode.season, episode.episode, episode.title) ?? 'Episode')
    : [mediaYear(media), mediaTypeLabel(media.type)].filter(Boolean).join(' · ');

  const activeSource = playVariables?.source ?? null;
  const activeQuality = activeSource ? qualityText(activeSource) : null;
  const pendingLabel = activeSource
    ? `${autoStarting ? 'Starting best match — ' : 'Starting '}${activeSource.providerName}${activeQuality ? ` · ${activeQuality}` : ''}…`
    : 'Starting playback…';

  const engineError = playError !== null && playError !== undefined && isMpvEngineError(playError);

  const closeAndGo = (path: string) => {
    if (playPending) return;
    onClose();
    navigate(path);
  };

  const warningsNotice =
    warnings.length > 0 ? (
      <InlineNotice tone="warning">
        <div className="flex min-w-0 items-start gap-2.5">
          <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden />
          <div className="min-w-0">
            <p className="font-medium text-warning">Some providers reported problems</p>
            <ul className="mt-1 list-inside list-disc space-y-0.5 text-copy-secondary">
              {warnings.slice(0, 4).map((warning, index) => (
                <li key={`${index}-${warning}`} className="break-words">
                  {warning}
                </li>
              ))}
            </ul>
            {warnings.length > 4 ? (
              <p className="mt-1 text-xs text-copy-muted">+{warnings.length - 4} more</p>
            ) : null}
          </div>
        </div>
      </InlineNotice>
    ) : null;

  const playErrorText = playError !== null && playError !== undefined ? errorMessage(playError) : '';
  // A cancellation is not a failure; hide the conflict error from the cancelled start.
  const playErrorNotice =
    playError !== null && playError !== undefined && !/cancelled/i.test(playErrorText) ? (
      <InlineNotice tone="error">
        <div className="flex w-full min-w-0 flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex min-w-0 items-start gap-2.5">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden />
            <div className="min-w-0">
              <p className="font-medium text-[#ff8b90]">Playback could not start</p>
              <p className="mt-0.5 break-words text-copy-secondary">{playErrorText}</p>
            </div>
          </div>
          {engineError ? (
            <Button
              variant="outline"
              size="sm"
              className="shrink-0 self-start sm:self-auto"
              icon={<Server className="h-3.5 w-3.5" />}
              onClick={() => closeAndGo('/settings?section=playback')}
            >
              Open Playback Settings
            </Button>
          ) : null}
        </div>
      </InlineNotice>
    ) : null;

  const pendingNotice = playPending ? (
    <InlineNotice className="border-brand/25 bg-brand/[0.06] text-white">
      <span className="flex w-full min-w-0 items-center justify-between gap-3">
        <span className="flex min-w-0 items-center gap-2.5" role="status">
          <Loader2 className="h-4 w-4 shrink-0 animate-spin text-brand" aria-hidden />
          <span className="min-w-0 truncate font-medium">{pendingLabel}</span>
        </span>
        <Button
          variant="outline"
          size="sm"
          className="shrink-0"
          icon={<X className="h-3.5 w-3.5" aria-hidden />}
          onClick={cancelPending}
        >
          Cancel
        </Button>
      </span>
    </InlineNotice>
  ) : null;

  return (
    <Modal
      open={open}
      onClose={handleClose}
      title={`Play ${media.name}`}
      description={subtitle}
      size="xl"
      bodyClassName="space-y-4"
    >
      {canResume ? (
        <div className="flex items-center justify-between gap-4 rounded-xl border border-white/[0.08] bg-white/[0.03] px-4 py-3">
          <div className="min-w-0">
            <p className="text-sm font-semibold text-white">
              Resume from {formatSeconds(resumePosition ?? 0)}
            </p>
            <p className="mt-0.5 text-xs leading-relaxed text-copy-secondary">
              Turn off to start this {episode ? 'episode' : 'title'} from the beginning.
            </p>
          </div>
          <Toggle
            checked={resumeOn}
            onChange={setResumeOn}
            label="Resume from saved position"
            disabled={playPending}
          />
        </div>
      ) : null}

      {playErrorNotice}
      {pendingNotice}
      {warningsNotice}

      {streamsQuery.isPending ? (
        <div className="space-y-4" aria-busy="true">
          <p className="flex items-center gap-2.5 text-sm text-copy-secondary" role="status">
            <Loader2 className="h-4 w-4 animate-spin text-brand" aria-hidden />
            Querying providers…
          </p>
          {[0, 1, 2, 3].map((index) => (
            <SourceRowSkeleton key={index} />
          ))}
        </div>
      ) : streamsQuery.isError ? (
        <ErrorState
          title="Couldn't query stream providers"
          message={errorMessage(streamsQuery.error)}
          onRetry={() => void streamsQuery.refetch()}
        />
      ) : allSources.length === 0 ? (
        <EmptyState
          icon={SearchX}
          title="No sources found for this title"
          description="Install a stream add-on for this type of content, or configure a provider in Settings → Streaming."
          action={
            <div className="flex flex-wrap items-center justify-center gap-2.5">
              <Button
                variant="primary"
                icon={<Puzzle className="h-4 w-4" />}
                onClick={() => closeAndGo('/addons')}
              >
                Open Add-ons
              </Button>
              <Button
                variant="secondary"
                icon={<Server className="h-4 w-4" />}
                onClick={() => closeAndGo('/settings?section=streaming')}
              >
                Open Providers
              </Button>
            </div>
          }
        />
      ) : (
        <>
          <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <div className="min-w-0">
              <p className="text-sm font-medium text-white">
                {allSources.length} {allSources.length === 1 ? 'source' : 'sources'} from {providerCount}{' '}
                {providerCount === 1 ? 'provider' : 'providers'}
                {visibleSources.length !== allSources.length ? (
                  <span className="text-copy-muted"> · showing {visibleSources.length}</span>
                ) : null}
              </p>
              <p className="mt-0.5 flex items-center gap-1.5 text-xs text-copy-muted">
                <ArrowUpDown className="h-3 w-3" aria-hidden />
                Sorted by {SOURCE_SORT_LABEL[sort].toLowerCase()}
                {streamsQuery.isFetching ? ' · refreshing…' : ''}
              </p>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <SelectInput
                aria-label="Filter by quality"
                className="h-9 w-[136px] text-xs"
                value={qualityFilter}
                disabled={playPending}
                onChange={(event: ChangeEvent<HTMLSelectElement>) => setQualityFilter(event.target.value)}
                options={[
                  { value: 'all', label: 'All qualities' },
                  ...qualities.map((quality) => ({ value: quality, label: quality })),
                ]}
              />
              <SelectInput
                aria-label="Sort sources"
                className="h-9 w-[156px] text-xs"
                value={sort}
                disabled={playPending}
                onChange={(event: ChangeEvent<HTMLSelectElement>) => setSort(event.target.value as SourceSort)}
                options={SOURCE_SORT_OPTIONS}
              />
              <Button
                variant="secondary"
                size="icon"
                className="h-9 w-9 shrink-0 rounded-md"
                aria-label="Refresh sources"
                title="Refresh sources"
                disabled={streamsQuery.isFetching || playPending}
                onClick={() => void streamsQuery.refetch()}
                icon={
                  streamsQuery.isFetching ? (
                    <Loader2 className="h-4 w-4 animate-spin" aria-hidden />
                  ) : (
                    <RefreshCw className="h-4 w-4" aria-hidden />
                  )
                }
              />
            </div>
          </div>

          {visibleSources.length === 0 ? (
            <EmptyState
              icon={ListFilter}
              title="No sources match this filter"
              description={`Nothing in this result set is labelled "${qualityFilter}". Clear the filter to see every source again.`}
              className="py-10"
              action={
                <Button variant="secondary" size="sm" onClick={() => setQualityFilter('all')}>
                  Clear quality filter
                </Button>
              }
            />
          ) : (
            <div className="space-y-2.5" role="list" aria-label="Available sources">
              {visibleSources.map((source) => (
                <div role="listitem" key={source.id}>
                  <SourceCard
                    source={source}
                    best={recommendedSource?.id === source.id}
                    disabled={playPending}
                    starting={playPending && playVariables?.source.id === source.id}
                    onSelect={handleManualSelect}
                  />
                </div>
              ))}
            </div>
          )}
        </>
      )}
    </Modal>
  );
}
