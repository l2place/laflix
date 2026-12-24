import type {
  AddonConfigUpdate,
  AddonHealth,
  BackupPayload,
  BootstrapResponse,
  CatalogDef,
  CatalogPage,
  Collection,
  CreateCollectionRequest,
  HomeConfig,
  HomeResponse,
  ImportSummary,
  InstalledAddon,
  LibraryResponse,
  MediaRefRequest,
  MetaDetail,
  PlayRequest,
  PlayerCommand,
  PlayerState,
  PlaybackProgress,
  ProgressUpdateRequest,
  ProviderRecord,
  ProviderUpsert,
  RegistryAddon,
  SearchHistoryEntry,
  SearchResponse,
  Settings,
  StorageReport,
  StreamCandidate,
  StreamsResponse,
  SubtitleConvertResult,
  SubtitleSyncResult,
  SubtitleTrack,
  TorrentStatus,
  UpdateCollectionRequest,
  CollectionItemRequest,
  WatchHistoryEntry,
  WebPlayerCommand,
  WebPlayerSession,
  HistoryAddRequest,
} from '@/types/api';

export class ApiError extends Error {
  code: string;
  status: number;
  constructor(message: string, code: string, status: number) {
    super(message);
    this.name = 'ApiError';
    this.code = code;
    this.status = status;
  }
}

interface ApiBootstrap {
  baseUrl: string;
  token: string;
}

declare global {
  interface Window {
    __LAFLIX_BOOTSTRAP__?: ApiBootstrap;
  }
}

let bootstrapPromise: Promise<ApiBootstrap> | null = null;

/**
 * Resolve how to reach the local Rust API.
 * 1. Tauri desktop shell injects `window.__LAFLIX_BOOTSTRAP__` before load.
 * 2. Build-time env (`VITE_LAFLIX_API_URL` + `VITE_LAFLIX_TOKEN`) for static hosting.
 * 3. Dev server middleware `/__laflix/bootstrap` (reads the standalone API's port/token files).
 */
export function resolveBootstrap(): Promise<ApiBootstrap> {
  if (bootstrapPromise) return bootstrapPromise;
  bootstrapPromise = (async () => {
    if (window.__LAFLIX_BOOTSTRAP__) return window.__LAFLIX_BOOTSTRAP__;
    // Tauri desktop shell: the webview asks the Rust shell for the per-run
    // loopback base URL + bearer token through a Tauri command.
    const internals = (window as unknown as {
      __TAURI_INTERNALS__?: { invoke?: (cmd: string, args?: unknown) => Promise<unknown> };
    }).__TAURI_INTERNALS__;
    if (internals?.invoke) {
      try {
        const info = (await internals.invoke('api_bootstrap')) as Partial<ApiBootstrap> | null;
        if (info?.baseUrl && info?.token) {
          return { baseUrl: info.baseUrl.replace(/\/$/, ''), token: info.token };
        }
      } catch {
        /* fall through to the dev bootstrap below */
      }
    }
    // Android TV shell: the WebView exposes a small JS interface whose
    // `getBootstrap()` returns the loopback URL + token from the embedded Rust
    // core (JSON string), or null with `getLastError()` when the core is absent.
    const androidBridge = (window as unknown as {
      LaflixAndroid?: { getBootstrap?: () => string | null; getLastError?: () => string };
    }).LaflixAndroid;
    if (androidBridge?.getBootstrap) {
      try {
        const raw = androidBridge.getBootstrap();
        if (raw) {
          const info = JSON.parse(raw) as Partial<ApiBootstrap>;
          if (info.baseUrl && info.token) {
            return { baseUrl: info.baseUrl.replace(/\/$/, ''), token: info.token };
          }
        } else {
          const reason = androidBridge.getLastError?.();
          throw new ApiError(
            reason || 'The native LAFLIX core is not available in this Android build yet.',
            'android_core_unavailable',
            503,
          );
        }
      } catch (err) {
        if (err instanceof ApiError) throw err;
      }
    }
    const envUrl = import.meta.env.VITE_LAFLIX_API_URL as string | undefined;
    const envToken = import.meta.env.VITE_LAFLIX_TOKEN as string | undefined;
    if (envUrl && envToken) return { baseUrl: envUrl.replace(/\/$/, ''), token: envToken };
    try {
      const res = await fetch('/__laflix/bootstrap', { cache: 'no-store' });
      if (!res.ok) {
        let detail = `bootstrap endpoint returned ${res.status}`;
        try {
          const body = await res.json();
          detail = body?.error?.message ?? detail;
        } catch {
          /* keep default detail */
        }
        throw new ApiError(detail, 'api_not_running', res.status);
      }
      return (await res.json()) as ApiBootstrap;
    } catch (err) {
      if (err instanceof ApiError) throw err;
      throw new ApiError(
        'Unable to reach the local LAFLIX API. Start the Rust backend and try again.',
        'api_not_running',
        503,
      );
    }
  })();
  bootstrapPromise.catch(() => {
    bootstrapPromise = null;
  });
  return bootstrapPromise;
}

/** Reset cached bootstrap (used by tests). */
export function resetBootstrapCache() {
  bootstrapPromise = null;
}

interface RequestOptions {
  method?: string;
  body?: unknown;
  query?: Record<string, string | number | boolean | null | undefined>;
  signal?: AbortSignal;
  timeoutMs?: number;
}

export function buildQuery(query?: Record<string, string | number | boolean | null | undefined>): string {
  if (!query) return '';
  const parts: string[] = [];
  for (const [key, value] of Object.entries(query)) {
    if (value === undefined || value === null || value === '') continue;
    parts.push(`${encodeURIComponent(key)}=${encodeURIComponent(String(value))}`);
  }
  return parts.length ? `?${parts.join('&')}` : '';
}

export async function apiRequest<T>(path: string, options: RequestOptions = {}): Promise<T> {
  const { baseUrl, token } = await resolveBootstrap();
  const url = `${baseUrl}${path}${buildQuery(options.query)}`;
  const controller = new AbortController();
  const timeout = window.setTimeout(() => controller.abort(), options.timeoutMs ?? 30_000);
  const onExternalAbort = () => controller.abort();
  options.signal?.addEventListener('abort', onExternalAbort);
  try {
    const res = await fetch(url, {
      method: options.method ?? 'GET',
      headers: {
        Authorization: `Bearer ${token}`,
        Accept: 'application/json',
        ...(options.body !== undefined ? { 'Content-Type': 'application/json' } : {}),
      },
      body: options.body !== undefined ? JSON.stringify(options.body) : undefined,
      signal: controller.signal,
    });
    if (!res.ok) {
      let code = 'error';
      let message = `Request failed (${res.status})`;
      try {
        const data = await res.json();
        if (data?.error) {
          code = data.error.code ?? code;
          message = data.error.message ?? message;
        }
      } catch {
        /* non-JSON error body */
      }
      throw new ApiError(message, code, res.status);
    }
    if (res.status === 204) return undefined as T;
    return (await res.json()) as T;
  } catch (err) {
    if (err instanceof ApiError) throw err;
    if (err instanceof DOMException && err.name === 'AbortError') {
      throw new ApiError('The request timed out or was cancelled.', 'timeout', 504);
    }
    throw new ApiError(
      'Could not reach the local LAFLIX service. Is the backend still running?',
      'network_error',
      0,
    );
  } finally {
    window.clearTimeout(timeout);
    options.signal?.removeEventListener('abort', onExternalAbort);
  }
}

/* ------------------------------------------------------------------ helpers */

export function errorMessage(err: unknown): string {
  if (err instanceof ApiError) return err.message;
  if (err instanceof Error) return err.message;
  return 'Something went wrong.';
}

export function isApiError(err: unknown): err is ApiError {
  return err instanceof ApiError;
}

/* ----------------------------------------------------------------- endpoints */

export const api = {
  system: {
    health: () => apiRequest<{ status: string; version: string; name: string }>('/api/health'),
    bootstrap: () => apiRequest<BootstrapResponse>('/api/bootstrap'),
  },

  home: {
    get: () => apiRequest<HomeResponse>('/api/home', { timeoutMs: 60_000 }),
    config: () => apiRequest<HomeConfig>('/api/home/config'),
    saveConfig: (config: HomeConfig) =>
      apiRequest<HomeConfig>('/api/home/config', { method: 'PUT', body: config }),
  },

  catalog: {
    list: (type?: string) =>
      apiRequest<CatalogDef[]>('/api/catalogs', { query: { type } }),
    page: (params: {
      type: string;
      catalogId: string;
      addonId?: string | null;
      skip?: number;
      genre?: string;
      search?: string;
    }) =>
      apiRequest<CatalogPage>(
        `/api/catalog/${encodeURIComponent(params.type)}/${encodeURIComponent(params.catalogId)}`,
        {
          query: {
            addonId: params.addonId ?? undefined,
            skip: params.skip ?? undefined,
            genre: params.genre ?? undefined,
            search: params.search ?? undefined,
          },
          timeoutMs: 60_000,
        },
      ),
    discover: (params: {
      type: string;
      catalogId?: string;
      addonId?: string | null;
      skip?: number;
      genres?: string[];
      year?: string;
      minRating?: number;
      query?: string;
    }) =>
      apiRequest<CatalogPage>('/api/discover', {
        query: {
          type: params.type,
          catalogId: params.catalogId ?? 'top',
          addonId: params.addonId ?? undefined,
          skip: params.skip ?? undefined,
          genres: params.genres?.length ? params.genres.join(',') : undefined,
          year: params.year || undefined,
          minRating: params.minRating ?? undefined,
          query: params.query || undefined,
        },
        timeoutMs: 60_000,
      }),
    meta: (type: string, id: string) =>
      apiRequest<MetaDetail>(`/api/meta/${encodeURIComponent(type)}/${encodeURIComponent(id)}`),
  },

  search: {
    query: (params: {
      q: string;
      types?: string[];
      genres?: string[];
      year?: string;
      minRating?: number;
    }) =>
      apiRequest<SearchResponse>('/api/search', {
        query: {
          q: params.q,
          types: params.types?.length ? params.types.join(',') : undefined,
          genres: params.genres?.length ? params.genres.join(',') : undefined,
          year: params.year || undefined,
          minRating: params.minRating ?? undefined,
        },
        timeoutMs: 60_000,
      }),
    suggestions: (q: string) =>
      apiRequest<{ suggestions: string[] }>('/api/search/suggestions', { query: { q } }),
    history: () => apiRequest<SearchHistoryEntry[]>('/api/search/history'),
    removeHistory: (query: string) =>
      apiRequest<{ removed: boolean }>(`/api/search/history/${encodeURIComponent(query)}`, {
        method: 'DELETE',
      }),
    clearHistory: () =>
      apiRequest<{ cleared: number }>('/api/search/history', { method: 'DELETE' }),
  },

  streams: {
    get: (params: {
      type: string;
      id: string;
      season?: number | null;
      episode?: number | null;
      episodeId?: string | null;
      title?: string;
      year?: string | null;
    }) =>
      apiRequest<StreamsResponse>(
        `/api/streams/${encodeURIComponent(params.type)}/${encodeURIComponent(params.id)}`,
        {
          query: {
            season: params.season ?? undefined,
            episode: params.episode ?? undefined,
            episodeId: params.episodeId ?? undefined,
            title: params.title,
            year: params.year ?? undefined,
          },
          timeoutMs: 60_000,
        },
      ),
    subtitles: (params: {
      type: string;
      id: string;
      season?: number | null;
      episode?: number | null;
      episodeId?: string | null;
      videoHash?: string | null;
      videoSize?: number | null;
      filename?: string | null;
    }) =>
      apiRequest<SubtitleTrack[]>(
        `/api/subtitles/${encodeURIComponent(params.type)}/${encodeURIComponent(params.id)}`,
        {
          query: {
            season: params.season ?? undefined,
            episode: params.episode ?? undefined,
            episodeId: params.episodeId ?? undefined,
            videoHash: params.videoHash ?? undefined,
            videoSize: params.videoSize ?? undefined,
            filename: params.filename ?? undefined,
          },
          timeoutMs: 45_000,
        },
      ),
    convertSubtitle: (body: { url: string; format?: string | null }) =>
      apiRequest<SubtitleConvertResult>('/api/subtitles/convert', { method: 'POST', body }),
  },

  player: {
    state: () => apiRequest<PlayerState>('/api/player'),
    play: (body: PlayRequest) =>
      apiRequest<PlayerState>('/api/play', { method: 'POST', body, timeoutMs: 90_000 }),
    command: (command: PlayerCommand) =>
      apiRequest<PlayerState>('/api/player/command', { method: 'POST', body: command }),
    torrents: () => apiRequest<TorrentStatus[]>('/api/torrents'),
  },

  webplayer: {
    /** Starts an in-window session (FFmpeg HLS when needed, direct URL otherwise). */
    start: (body: PlayRequest) =>
      apiRequest<WebPlayerSession>('/api/webplayer/start', { method: 'POST', body, timeoutMs: 120_000 }),
    state: () => apiRequest<WebPlayerSession | null>('/api/webplayer/state'),
    syncSubtitle: (
      cues: Array<{ start: number; end: number }>,
      positionSeconds: number,
    ) =>
      apiRequest<SubtitleSyncResult>('/api/webplayer/sync-subtitle', {
        method: 'POST',
        body: { cues, positionSeconds },
        timeoutMs: 60_000,
      }),
    command: (command: WebPlayerCommand) =>
      apiRequest<WebPlayerSession | null>('/api/webplayer/command', {
        method: 'POST',
        body: command,
        timeoutMs: 45_000,
      }),
    /** Resolve the base URL + token needed by hls.js for local HLS playlists. */
    hlsSource: async (streamUrl: string) => {
      const { baseUrl, token } = await resolveBootstrap();
      return {
        url: streamUrl.startsWith('http') ? streamUrl : `${baseUrl}${streamUrl}`,
        token,
      };
    },
  },

  library: {
    list: (params: { tab: string; sort?: string; q?: string }) =>
      apiRequest<LibraryResponse>('/api/library', { query: params }),
    addWatchlist: (body: MediaRefRequest) =>
      apiRequest<{ added: boolean }>('/api/watchlist', { method: 'POST', body }),
    removeWatchlist: (type: string, id: string) =>
      apiRequest<{ removed: boolean }>(
        `/api/watchlist/${encodeURIComponent(type)}/${encodeURIComponent(id)}`,
        { method: 'DELETE' },
      ),
    addFavorite: (body: MediaRefRequest) =>
      apiRequest<{ added: boolean }>('/api/favorites', { method: 'POST', body }),
    removeFavorite: (type: string, id: string) =>
      apiRequest<{ removed: boolean }>(
        `/api/favorites/${encodeURIComponent(type)}/${encodeURIComponent(id)}`,
        { method: 'DELETE' },
      ),
    markWatched: (body: MediaRefRequest) =>
      apiRequest<{ watched: boolean }>('/api/library/watched', { method: 'POST', body }),
    getProgress: (type: string, id: string) =>
      apiRequest<{ progress: PlaybackProgress | null }>(
        `/api/progress/${encodeURIComponent(type)}/${encodeURIComponent(id)}`,
      ),
    saveProgress: (body: ProgressUpdateRequest) =>
      apiRequest<PlaybackProgress>('/api/progress', { method: 'PUT', body }),
    deleteProgress: (type: string, id: string) =>
      apiRequest<{ removed: boolean }>(
        `/api/progress/${encodeURIComponent(type)}/${encodeURIComponent(id)}`,
        { method: 'DELETE' },
      ),
    history: (limit = 100) => apiRequest<WatchHistoryEntry[]>('/api/history', { query: { limit } }),
    addHistory: (body: HistoryAddRequest) =>
      apiRequest<{ added: boolean; id: number }>('/api/history', { method: 'POST', body }),
    clearHistory: () => apiRequest<{ cleared: number }>('/api/history', { method: 'DELETE' }),
    removeHistory: (id: number) =>
      apiRequest<{ removed: boolean }>(`/api/history/${id}`, { method: 'DELETE' }),
    collections: {
      list: () => apiRequest<Collection[]>('/api/collections'),
      create: (body: CreateCollectionRequest) =>
        apiRequest<Collection>('/api/collections', { method: 'POST', body }),
      update: (id: string, body: UpdateCollectionRequest) =>
        apiRequest<Collection>(`/api/collections/${encodeURIComponent(id)}`, {
          method: 'PATCH',
          body,
        }),
      remove: (id: string) =>
        apiRequest<{ deleted: boolean }>(`/api/collections/${encodeURIComponent(id)}`, {
          method: 'DELETE',
        }),
      addItem: (id: string, body: CollectionItemRequest) =>
        apiRequest<Collection>(`/api/collections/${encodeURIComponent(id)}/items`, {
          method: 'POST',
          body,
        }),
      removeItem: (id: string, type: string, mediaId: string) =>
        apiRequest<Collection>(
          `/api/collections/${encodeURIComponent(id)}/items/${encodeURIComponent(type)}/${encodeURIComponent(mediaId)}`,
          { method: 'DELETE' },
        ),
    },
  },

  addons: {
    list: () => apiRequest<InstalledAddon[]>('/api/addons'),
    install: (manifestUrl: string) =>
      apiRequest<InstalledAddon>('/api/addons', { method: 'POST', body: { manifestUrl }, timeoutMs: 45_000 }),
    update: (id: string, patch: AddonConfigUpdate) =>
      apiRequest<InstalledAddon>(`/api/addons/${encodeURIComponent(id)}`, {
        method: 'PATCH',
        body: patch,
      }),
    remove: (id: string) =>
      apiRequest<{ removed: boolean }>(`/api/addons/${encodeURIComponent(id)}`, {
        method: 'DELETE',
      }),
    health: (id: string) =>
      apiRequest<AddonHealth>(`/api/addons/${encodeURIComponent(id)}/health`, { method: 'POST' }),
    healthAll: () =>
      apiRequest<AddonHealth[]>('/api/addons/health', { method: 'POST', timeoutMs: 60_000 }),
    registry: (refresh = false) =>
      apiRequest<RegistryAddon[]>('/api/addons/registry', {
        timeoutMs: 90_000,
        query: { refresh: refresh ? 1 : undefined },
      }),
  },

  providers: {
    list: () => apiRequest<ProviderRecord[]>('/api/providers'),
    create: (body: ProviderUpsert) =>
      apiRequest<ProviderRecord>('/api/providers', { method: 'POST', body }),
    update: (id: string, body: ProviderUpsert) =>
      apiRequest<ProviderRecord>(`/api/providers/${encodeURIComponent(id)}`, {
        method: 'PUT',
        body,
      }),
    remove: (id: string) =>
      apiRequest<{ removed: boolean }>(`/api/providers/${encodeURIComponent(id)}`, {
        method: 'DELETE',
      }),
  },

  settings: {
    get: () => apiRequest<Settings>('/api/settings'),
    save: (settings: Settings) =>
      apiRequest<Settings>('/api/settings', { method: 'PUT', body: settings }),
  },

  storage: {
    report: () => apiRequest<StorageReport>('/api/storage'),
    clearCache: () =>
      apiRequest<{ clearedEntries: number; storage: StorageReport }>('/api/storage/cache/clear', {
        method: 'POST',
      }),
    backup: () => apiRequest<BackupPayload>('/api/backup'),
    importBackup: (payload: BackupPayload) =>
      apiRequest<ImportSummary>('/api/backup', { method: 'POST', body: payload, timeoutMs: 60_000 }),
    clearActivity: () => apiRequest<{ cleared: boolean }>('/api/privacy/clear-activity', { method: 'POST' }),
    reset: (body: { confirm: boolean; keepAddons: boolean; keepProviders: boolean }) =>
      apiRequest<{ reset: boolean }>('/api/privacy/reset', { method: 'POST', body }),
  },
};

export type { StreamCandidate };
