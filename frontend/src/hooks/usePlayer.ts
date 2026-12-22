import { useCallback, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { api, errorMessage } from '@/lib/api';
import { toast } from '@/stores/uiStore';
import type {
  NextEpisodeRef,
  PlayRequest,
  PlaybackSessionInfo,
  PlayerCommand,
  PlayerState,
} from '@/types/api';

export const PLAYER_KEY = ['player'] as const;

/** Polls the local player state once per second while the player page is open. */
export function usePlayerState() {
  return useQuery({
    queryKey: PLAYER_KEY,
    queryFn: api.player.state,
    refetchInterval: 1000,
    refetchIntervalInBackground: true,
    staleTime: 0,
    retry: 1,
  });
}

/** Sends a player command and writes the returned snapshot straight into the cache. */
export function usePlayerCommand() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (command: PlayerCommand) => api.player.command(command),
    onSuccess: (state) => {
      queryClient.setQueryData<PlayerState>(PLAYER_KEY, state);
    },
    onError: (err) => {
      toast(errorMessage(err), 'error');
    },
  });
}

/** Starts a stream via POST /api/play and seeds the player cache with the returned state. */
export function useStartPlayback() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (request: PlayRequest) => api.player.play(request),
    onSuccess: (state) => {
      queryClient.setQueryData<PlayerState>(PLAYER_KEY, state);
    },
  });
}

/**
 * Best-effort stop for leaving the player. Deliberately fire-and-forget and
 * cache-silent: navigation must never block on it, and a late stop response
 * must not overwrite the state of the next playback session.
 */
export function useStopPlayback() {
  return useCallback(() => {
    void api.player.command({ action: 'stop' }).catch(() => undefined);
  }, []);
}

const STOP_WAIT_MS = 2500;

export interface NextEpisodeNavigation {
  next: NextEpisodeRef | null;
  goNext: () => Promise<void>;
  pending: boolean;
}

/**
 * "Next episode" hands off to DetailsPage with `?play=1&episode=<videoId>` so
 * source selection, resume handling and next-episode calculation stay in one
 * place. Playback is stopped first (bounded wait) so progress is saved and the
 * old stream does not race the new auto-start.
 */
export function useNextEpisode(session: PlaybackSessionInfo | null): NextEpisodeNavigation {
  const navigate = useNavigate();
  const [pending, setPending] = useState(false);
  const next = session?.nextEpisode ?? null;

  const goNext = useCallback(async () => {
    if (!session || !next || pending) return;
    setPending(true);
    try {
      await Promise.race([
        api.player.command({ action: 'stop' }).catch(() => undefined),
        new Promise<void>((resolve) => {
          window.setTimeout(resolve, STOP_WAIT_MS);
        }),
      ]);
    } finally {
      const params = new URLSearchParams({ play: '1', episode: next.videoId });
      navigate(
        `/details/${encodeURIComponent(session.mediaType)}/${encodeURIComponent(session.mediaId)}?${params.toString()}`,
      );
    }
  }, [navigate, next, pending, session]);

  return { next, goNext, pending };
}
