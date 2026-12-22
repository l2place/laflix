import { useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate, useParams, useSearchParams } from 'react-router-dom';
import { useQuery } from '@tanstack/react-query';
import { Compass, Puzzle } from 'lucide-react';
import type { PlaybackProgress, Video } from '@/types/api';
import { ApiError, api, errorMessage } from '@/lib/api';
import { cn } from '@/lib/utils';
import { toast } from '@/stores/uiStore';
import { useMarkWatched, useToggleFavorite, useToggleWatchlist } from '@/hooks/useMediaActions';
import { Button } from '@/components/ui/Button';
import { EmptyState, ErrorState } from '@/components/ui/States';
import { MediaRow } from '@/components/media/MediaRow';
import { DetailsSkeleton } from '@/components/details/DetailsSkeleton';
import { DetailsHero } from '@/components/details/DetailsHero';
import { EpisodeList } from '@/components/details/EpisodeList';
import {
  CastSection,
  CreditsGrid,
  DetailsInfoCard,
  SynopsisSection,
  TrailersSection,
} from '@/components/details/DetailsSections';
import { CollectionModal } from '@/components/details/CollectionModal';
import {
  defaultSeasonFor,
  groupEpisodes,
  isEpisodic,
  seasonOf,
} from '@/components/details/episodeUtils';
import { SourcePicker } from '@/components/sources/SourcePicker';

export default function DetailsPage() {
  const params = useParams<{ type?: string; id?: string }>();
  const type = params.type ?? '';
  const id = params.id ?? '';

  if (!type || !id) {
    return (
      <div className="container-page flex min-h-[70vh] items-center justify-center pb-20 pt-28 sm:pt-32">
        <EmptyState
          icon={Compass}
          title="Title not found in your installed add-ons"
          description="This link is missing a title type or id. Pick a title from Discover or Home instead."
          className="w-full max-w-xl"
        />
      </div>
    );
  }

  return <DetailsContent key={`${type}/${id}`} type={type} id={id} />;
}

function DetailsContent({ type, id }: { type: string; id: string }) {
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const wantPlay = searchParams.get('play') === '1';
  const requestedEpisodeId = searchParams.get('episode');

  const metaQuery = useQuery({
    queryKey: ['meta', type, id],
    queryFn: () => api.catalog.meta(type, id),
    staleTime: 30_000,
    retry: (failureCount, error) => {
      if (error instanceof ApiError && error.status === 404) return false;
      return failureCount < 2;
    },
  });

  const progressQuery = useQuery({
    queryKey: ['progress', type, id],
    queryFn: () => api.library.getProgress(type, id),
    staleTime: 0,
    refetchOnMount: 'always',
    retry: false,
  });

  const toggleWatchlist = useToggleWatchlist();
  const toggleFavorite = useToggleFavorite();
  const markWatched = useMarkWatched();

  const meta = metaQuery.data ?? null;
  const savedProgress: PlaybackProgress | null = progressQuery.data?.progress ?? null;
  const progressSettling = progressQuery.isPending || progressQuery.isFetching;

  const [watchlistOverride, setWatchlistOverride] = useState<boolean | null>(null);
  const [favoriteOverride, setFavoriteOverride] = useState<boolean | null>(null);
  const [watchedOverride, setWatchedOverride] = useState<boolean | null>(null);
  const [collectionOpen, setCollectionOpen] = useState(false);
  const [seasonChoice, setSeasonChoice] = useState<number | null>(null);
  const [episodeChoice, setEpisodeChoice] = useState<string | null>(null);
  const [picker, setPicker] = useState<{
    open: boolean;
    autoStart: boolean;
    episode: Video | null;
  }>({ open: false, autoStart: false, episode: null });
  const autoOpenedRef = useRef(false);

  const episodeMode = useMemo(() => (meta ? isEpisodic(meta) : false), [meta]);
  const groups = useMemo(
    () => (meta && episodeMode ? groupEpisodes(meta.videos) : []),
    [meta, episodeMode],
  );
  const allEpisodes = useMemo(() => groups.flatMap((group) => group.episodes), [groups]);

  const requestedEpisode = useMemo(
    () =>
      requestedEpisodeId
        ? (allEpisodes.find((video) => video.id === requestedEpisodeId) ?? null)
        : null,
    [requestedEpisodeId, allEpisodes],
  );
  const episodeChoiceVideo = useMemo(
    () => (episodeChoice ? (allEpisodes.find((video) => video.id === episodeChoice) ?? null) : null),
    [episodeChoice, allEpisodes],
  );
  const fallbackSeason = useMemo(
    () => defaultSeasonFor(groups, savedProgress),
    [groups, savedProgress],
  );

  const selectedSeason =
    seasonChoice ??
    (episodeChoiceVideo
      ? seasonOf(episodeChoiceVideo)
      : requestedEpisode
        ? seasonOf(requestedEpisode)
        : null) ??
    fallbackSeason ??
    0;

  const currentGroup = useMemo(
    () => groups.find((group) => group.season === selectedSeason) ?? groups[0] ?? null,
    [groups, selectedSeason],
  );

  const selectedEpisode = useMemo<Video | null>(() => {
    if (!episodeMode) return null;
    const groupSeason = currentGroup?.season ?? selectedSeason;
    if (episodeChoiceVideo && seasonOf(episodeChoiceVideo) === groupSeason) return episodeChoiceVideo;
    if (requestedEpisode && seasonOf(requestedEpisode) === groupSeason) return requestedEpisode;
    if (seasonChoice === null && savedProgress?.episodeId) {
      const fromProgress = currentGroup?.episodes.find(
        (video) => video.id === savedProgress.episodeId,
      );
      if (fromProgress) return fromProgress;
    }
    return currentGroup?.episodes[0] ?? null;
  }, [
    episodeMode,
    episodeChoiceVideo,
    requestedEpisode,
    seasonChoice,
    savedProgress,
    currentGroup,
    selectedSeason,
  ]);

  // Clear optimistic action overrides once the server state catches up.
  useEffect(() => {
    setWatchlistOverride(null);
    setFavoriteOverride(null);
    setWatchedOverride(null);
  }, [meta?.id, meta?.inWatchlist, meta?.isFavorite, meta?.watched]);

  // `?play=1` opens the source picker once, after progress has settled so the
  // default episode and resume position are already known.
  useEffect(() => {
    if (!wantPlay || autoOpenedRef.current) return;
    if (!meta) return;
    if (progressSettling) return;
    autoOpenedRef.current = true;
    setPicker({
      open: true,
      autoStart: true,
      episode: episodeMode ? selectedEpisode : null,
    });
  }, [wantPlay, meta, progressSettling, episodeMode, selectedEpisode]);

  if (metaQuery.isPending) return <DetailsSkeleton />;

  if (metaQuery.isError || !meta) {
    const notFound = metaQuery.error instanceof ApiError && metaQuery.error.status === 404;
    if (notFound) {
      return (
        <div className="container-page flex min-h-[70vh] items-center justify-center pb-20 pt-28 sm:pt-32">
          <EmptyState
            icon={Compass}
            title="Title not found in your installed add-ons"
            description="The metadata add-on that supplied this title may be disabled, removed, or unreachable. Re-enable it in Add-ons, or browse Discover for something else."
            className="w-full max-w-xl"
            action={
              <div className="flex flex-wrap items-center justify-center gap-2.5">
                <Button
                  variant="primary"
                  icon={<Puzzle className="h-4 w-4" aria-hidden />}
                  onClick={() => navigate('/addons')}
                >
                  Open Add-ons
                </Button>
                <Button
                  variant="secondary"
                  icon={<Compass className="h-4 w-4" aria-hidden />}
                  onClick={() => navigate('/discover')}
                >
                  Discover
                </Button>
              </div>
            }
          />
        </div>
      );
    }
    return (
      <div className="container-page pb-24 pt-28 sm:pt-32">
        <ErrorState
          title="Couldn't load this title"
          message={errorMessage(metaQuery.error)}
          onRetry={() => void metaQuery.refetch()}
          className="mx-auto mt-8 max-w-xl"
        />
      </div>
    );
  }

  const inWatchlist = watchlistOverride ?? meta.inWatchlist;
  const isFavorite = favoriteOverride ?? meta.isFavorite;
  const watched = watchedOverride ?? meta.watched;

  const handleToggleWatchlist = () => {
    const next = !inWatchlist;
    setWatchlistOverride(next);
    toggleWatchlist.mutate(
      { media: meta, next },
      { onError: () => setWatchlistOverride(null) },
    );
  };

  const handleToggleFavorite = () => {
    const next = !isFavorite;
    setFavoriteOverride(next);
    toggleFavorite.mutate(
      { media: meta, next },
      { onError: () => setFavoriteOverride(null) },
    );
  };

  const handleMarkWatched = () => {
    if (watched) return;
    setWatchedOverride(true);
    markWatched.mutate({ media: meta }, { onError: () => setWatchedOverride(null) });
  };

  const handleShare = () => {
    const url = `${window.location.origin}${window.location.pathname}`;
    void (async () => {
      try {
        if (navigator.clipboard?.writeText) {
          await navigator.clipboard.writeText(url);
          toast('Link copied to clipboard', 'success');
          return;
        }
      } catch {
        /* clipboard denied or unavailable — fall back to the prompt below */
      }
      window.prompt('Copy this link', url);
    })();
  };

  const handleSelectSeason = (season: number) => {
    setSeasonChoice(season);
    if (episodeChoiceVideo && seasonOf(episodeChoiceVideo) !== season) {
      setEpisodeChoice(null);
    }
  };

  const openPicker = (autoStart: boolean, episode: Video | null) => {
    setPicker({ open: true, autoStart, episode: episodeMode ? episode : null });
  };

  const handlePlay = () => openPicker(true, selectedEpisode);
  const handleSelectSource = () => openPicker(false, selectedEpisode);

  const handlePlayEpisode = (video: Video) => {
    setEpisodeChoice(video.id);
    setPicker({ open: true, autoStart: false, episode: video });
  };

  const hasCredits =
    meta.director.length > 0 ||
    meta.writer.length > 0 ||
    Boolean(meta.country?.trim()) ||
    Boolean(meta.awards?.trim());
  const hasCast = meta.cast.length > 0;
  const hasTrailers = meta.trailerYoutubeIds.length > 0;
  const hasSideContent = hasCast || hasCredits || hasTrailers;

  return (
    <div className="min-h-screen bg-ink pb-24">
      <DetailsHero
        media={meta}
        progress={savedProgress}
        inWatchlist={inWatchlist}
        isFavorite={isFavorite}
        watched={watched}
        watchlistPending={toggleWatchlist.isPending}
        favoritePending={toggleFavorite.isPending}
        watchedPending={markWatched.isPending}
        onPlay={handlePlay}
        onSelectSource={handleSelectSource}
        onToggleWatchlist={handleToggleWatchlist}
        onToggleFavorite={handleToggleFavorite}
        onMarkWatched={handleMarkWatched}
        onShare={handleShare}
        onOpenCollection={() => setCollectionOpen(true)}
      />

      <div className="container-page relative z-10 space-y-10 pt-2 sm:space-y-12">
        {meta.description?.trim() ? <SynopsisSection description={meta.description} /> : null}

        {episodeMode && currentGroup ? (
          <EpisodeList
            groups={groups}
            currentGroup={currentGroup}
            selectedEpisodeId={selectedEpisode?.id ?? null}
            progress={savedProgress}
            poster={meta.poster}
            onSelectSeason={handleSelectSeason}
            onPlayEpisode={handlePlayEpisode}
          />
        ) : null}

        <div
          className={cn(
            'grid gap-8',
            hasSideContent && 'lg:grid-cols-[minmax(0,1fr)_360px] lg:gap-12',
          )}
        >
          {hasSideContent ? (
            <div className="min-w-0 space-y-8">
              {hasCast ? <CastSection cast={meta.cast} /> : null}
              {hasCredits ? <CreditsGrid media={meta} /> : null}
              {hasTrailers ? <TrailersSection ids={meta.trailerYoutubeIds} /> : null}
            </div>
          ) : null}
          <DetailsInfoCard media={meta} />
        </div>
      </div>

      {meta.similar.length > 0 ? (
        <MediaRow title="More like this" items={meta.similar} className="mt-14" />
      ) : null}

      <SourcePicker
        open={picker.open}
        onClose={() => setPicker((current) => ({ ...current, open: false }))}
        media={meta}
        episode={picker.episode}
        autoStart={picker.autoStart}
        progress={savedProgress}
        progressPending={progressSettling}
      />

      <CollectionModal
        open={collectionOpen}
        onClose={() => setCollectionOpen(false)}
        media={meta}
      />
    </div>
  );
}
