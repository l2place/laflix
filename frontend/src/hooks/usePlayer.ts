import { useCallback, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, api, errorMessage } from '@/lib/api';
import { SETTINGS_KEY } from '@/hooks/useSettings';
import { toast } from '@/stores/uiStore';
import type {
  BootstrapResponse,
  NextEpisodeRef,
  PlayRequest,
  PlaybackSessionInfo,
  PlayerCommand,
  PlayerState,
  Settings,
  WebPlayerSession,
} from '@/types/api';

export const PLAYER_KEY = ['player'] as const;
export const WEBPLAYER_KEY = ['webplayer'] as const;
export const BOOTSTRAP_KEY = ['bootstrap'] as const;

export type PlayStartResult =
  | { mode: 'embedded'; session: WebPlayerSession }
  | { mode: 'mpv'; state: PlayerState };

/** Resolve which engine should start playback for the current settings. */
export function resolvePlaybackEngine(
  settings: Settings | undefined,
  bootstrap: BootstrapResponse | undefined,
): 'embedded' | 'mpv' {
  const engine = settings?.playback.playerEngine ?? 'embedded';
  if (engine === 'mpv') return 'mpv';
  const ffmpeg = bootstrap?.engine.ffmpegAvailable ?? false;
  const mpv = bootstrap?.engine.mpvAvailable ?? false;
  if (engine === 'auto') return ffmpeg || !mpv ? 'embedded' : 'mpv';
  return 'embedded';
}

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

/** Per-call cancellation check passed with a start request. */
export type StartPlaybackVariables = PlayRequest & { isCancelled?: () => boolean };

const cancelledError = () => new ApiError('Playback start cancelled.', 'conflict', 409);

/**
 * Starts playback. Embedded in-window playback is the default engine; the mpv
 * path stays available through Settings → Playback → Player engine. `auto`
 * prefers embedded and falls back to mpv when embedded preparation fails.
 *
 * Cancellation is checked here inside the mutation function (not only in
 * observer callbacks, which detach when the picker calls `reset()`): if a
 * cancelled request still finishes, the orphaned session is stopped before the
 * result can reach any query cache.
 */
export function useStartPlayback() {
  const queryClient = useQueryClient();
  return useMutation<PlayStartResult, Error, StartPlaybackVariables>({
    mutationFn: async (variables: StartPlaybackVariables) => {
      const { isCancelled, ...request } = variables;
      const settings = queryClient.getQueryData<Settings>(SETTINGS_KEY) ?? (await api.settings.get());
      queryClient.setQueryData(SETTINGS_KEY, settings);
      const bootstrap =
        queryClient.getQueryData<BootstrapResponse>(BOOTSTRAP_KEY) ?? (await api.system.bootstrap());
      queryClient.setQueryData(BOOTSTRAP_KEY, bootstrap);
      const engine = resolvePlaybackEngine(settings, bootstrap);
      if (engine === 'mpv') {
        const state = await api.player.play(request);
        if (isCancelled?.()) {
          await api.player.command({ action: 'stop' }).catch(() => undefined);
          throw cancelledError();
        }
        return { mode: 'mpv', state } satisfies PlayStartResult;
      }
      let session: WebPlayerSession;
      try {
        session = await api.webplayer.start(request);
      } catch (err) {
        if (isCancelled?.()) throw cancelledError();
        if (settings.playback.playerEngine === 'auto' && bootstrap.engine.mpvAvailable) {
          const state = await api.player.play(request);
          if (isCancelled?.()) {
            await api.player.command({ action: 'stop' }).catch(() => undefined);
            throw cancelledError();
          }
          return { mode: 'mpv', state } satisfies PlayStartResult;
        }
        throw err;
      }
      if (isCancelled?.()) {
        await api.webplayer.command({ action: 'stop' }).catch(() => undefined);
        throw cancelledError();
      }
      return { mode: 'embedded', session } satisfies PlayStartResult;
    },
    onSuccess: (result) => {
      if (result.mode === 'mpv') {
        queryClient.setQueryData<PlayerState>(PLAYER_KEY, result.state);
        queryClient.setQueryData<WebPlayerSession | null>(WEBPLAYER_KEY, null);
      } else {
        queryClient.setQueryData<WebPlayerSession | null>(WEBPLAYER_KEY, result.session);
        queryClient.setQueryData<PlayerState | undefined>(PLAYER_KEY, undefined);
      }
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
