import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { fetchManifest } from './addons';
import type { HistoryEntry, InstalledAddon, LibraryEntry, MetaItem, PlayingPayload, ProgressEntry, Settings } from './types';

const STORAGE_KEY = 'laflix.web.v1';

const DEFAULT_SETTINGS: Settings = {
  skipBack: 10,
  skipForward: 10,
  longSkip: 30,
  autoplayNext: true,
  posterSize: 'md',
  recentSearches: [],
  onboardingDone: false,
};

interface Persisted {
  settings: Settings;
  addons: InstalledAddon[];
  watchlist: Record<string, LibraryEntry>;
  favorites: Record<string, LibraryEntry>;
  progress: Record<string, ProgressEntry>;
  history: HistoryEntry[];
}

const EMPTY: Persisted = {
  settings: DEFAULT_SETTINGS,
  addons: [],
  watchlist: {},
  favorites: {},
  progress: {},
  history: [],
};

function loadState(): Persisted {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return EMPTY;
    const parsed = JSON.parse(raw) as Partial<Persisted>;
    return {
      settings: { ...DEFAULT_SETTINGS, ...(parsed.settings || {}) },
      addons: Array.isArray(parsed.addons) ? parsed.addons.filter((a) => a && a.manifest && a.url) : [],
      watchlist: parsed.watchlist && typeof parsed.watchlist === 'object' ? parsed.watchlist : {},
      favorites: parsed.favorites && typeof parsed.favorites === 'object' ? parsed.favorites : {},
      progress: parsed.progress && typeof parsed.progress === 'object' ? parsed.progress : {},
      history: Array.isArray(parsed.history) ? parsed.history : [],
    };
  } catch {
    return EMPTY;
  }
}

export function metaKeyOf(meta: Pick<MetaItem, 'type' | 'id'>): string {
  return `${meta.type}:${meta.id}`;
}

export interface Toast { id: number; message: string; tone: 'ok' | 'err' }

interface DetailsTarget {
  type: string;
  id: string;
  seed?: MetaItem;
}

interface Store {
  settings: Settings;
  addons: InstalledAddon[];
  enabledAddons: InstalledAddon[];
  watchlist: Record<string, LibraryEntry>;
  favorites: Record<string, LibraryEntry>;
  progress: Record<string, ProgressEntry>;
  history: HistoryEntry[];
  details: DetailsTarget | null;
  playing: PlayingPayload | null;
  toasts: Toast[];
  toast: (message: string, tone?: 'ok' | 'err') => void;
  dismissToast: (id: number) => void;
  openDetails: (meta: Pick<MetaItem, 'type' | 'id'> & Partial<MetaItem>) => void;
  closeDetails: () => void;
  startPlayback: (payload: PlayingPayload) => void;
  clearPlayback: () => void;
  installAddon: (input: string) => Promise<InstalledAddon>;
  removeAddon: (id: string) => void;
  toggleAddon: (id: string) => void;
  toggleWatchlist: (meta: MetaItem) => void;
  toggleFavorite: (meta: MetaItem) => void;
  saveProgress: (entry: Omit<ProgressEntry, 'updatedAt'>) => void;
  markWatched: (meta: MetaItem, episode?: ProgressEntry['episode'], position?: number, duration?: number) => void;
  removeProgress: (key: string) => void;
  clearHistory: () => void;
  updateSettings: (patch: Partial<Settings>) => void;
  pushRecentSearch: (q: string) => void;
  clearRecentSearches: () => void;
  exportData: () => string;
  importData: (json: string) => boolean;
  resetAll: () => void;
}

const StoreContext = createContext<Store | null>(null);

export function StoreProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<Persisted>(() => loadState());
  const [details, setDetails] = useState<DetailsTarget | null>(null);
  const [playing, setPlaying] = useState<PlayingPayload | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const toastSeq = useRef(1);

  useEffect(() => {
    try { localStorage.setItem(STORAGE_KEY, JSON.stringify(state)); } catch { /* quota or private mode */ }
  }, [state]);

  const toast = useCallback((message: string, tone: 'ok' | 'err' = 'ok') => {
    const id = toastSeq.current++;
    setToasts((t) => [...t.slice(-3), { id, message, tone }]);
    window.setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), 3200);
  }, []);

  const dismissToast = useCallback((id: number) => setToasts((t) => t.filter((x) => x.id !== id)), []);

  const installAddon = useCallback(async (input: string): Promise<InstalledAddon> => {
    const { url, manifest } = await fetchManifest(input);
    const addon: InstalledAddon = { url, manifest, enabled: true, installedAt: Date.now() };
    setState((s) => {
      const exists = s.addons.findIndex((a) => a.url === url || a.manifest.id === manifest.id);
      const addons = exists >= 0 ? s.addons.map((a, i) => (i === exists ? { ...addon } : a)) : [...s.addons, addon];
      return { ...s, addons, settings: { ...s.settings, onboardingDone: true } };
    });
    return addon;
  }, []);

  const removeAddon = useCallback((id: string) => {
    setState((s) => ({ ...s, addons: s.addons.filter((a) => a.manifest.id !== id) }));
  }, []);

  const toggleAddon = useCallback((id: string) => {
    setState((s) => ({ ...s, addons: s.addons.map((a) => (a.manifest.id === id ? { ...a, enabled: !a.enabled } : a)) }));
  }, []);

  const toggleWatchlist = useCallback((meta: MetaItem) => {
    const key = metaKeyOf(meta);
    setState((s) => {
      const next = { ...s.watchlist };
      if (next[key]) delete next[key];
      else next[key] = { key, meta, addedAt: Date.now() };
      return { ...s, watchlist: next };
    });
  }, []);

  const toggleFavorite = useCallback((meta: MetaItem) => {
    const key = metaKeyOf(meta);
    setState((s) => {
      const next = { ...s.favorites };
      if (next[key]) delete next[key];
      else next[key] = { key, meta, addedAt: Date.now() };
      return { ...s, favorites: next };
    });
  }, []);

  const saveProgress = useCallback((entry: Omit<ProgressEntry, 'updatedAt'>) => {
    setState((s) => ({
      ...s,
      progress: { ...s.progress, [entry.key]: { ...entry, updatedAt: Date.now() } },
    }));
  }, []);

  const markWatched = useCallback((meta: MetaItem, episode?: ProgressEntry['episode'], position = 0, duration = 0) => {
    const key = `${metaKeyOf(meta)}:${episode?.id || 'main'}`;
    setState((s) => {
      const existing = s.history.find((h) => h.key === key);
      const entry: HistoryEntry = { key, meta, episode, watchedAt: Date.now(), position, duration };
      const history = [entry, ...s.history.filter((h) => h.key !== key)].slice(0, 200);
      const progress = { ...s.progress };
      if (duration > 0 && position > duration - 15) delete progress[key];
      else progress[key] = { ...entry, updatedAt: Date.now() };
      return { ...s, history, progress };
    });
  }, []);

  const removeProgress = useCallback((key: string) => {
    setState((s) => {
      const progress = { ...s.progress };
      delete progress[key];
      return { ...s, progress };
    });
  }, []);

  const clearHistory = useCallback(() => {
    setState((s) => ({ ...s, history: [], progress: {} }));
  }, []);

  const updateSettings = useCallback((patch: Partial<Settings>) => {
    setState((s) => ({ ...s, settings: { ...s.settings, ...patch } }));
  }, []);

  const pushRecentSearch = useCallback((q: string) => {
    const query = q.trim();
    if (!query) return;
    setState((s) => {
      const rest = s.settings.recentSearches.filter((x) => x.toLowerCase() !== query.toLowerCase());
      return { ...s, settings: { ...s.settings, recentSearches: [query, ...rest].slice(0, 5) } };
    });
  }, []);

  const clearRecentSearches = useCallback(() => {
    setState((s) => ({ ...s, settings: { ...s.settings, recentSearches: [] } }));
  }, []);

  const exportData = useCallback(() => JSON.stringify({ version: 2, exportedAt: new Date().toISOString(), ...state }, null, 2), [state]);

  const importData = useCallback((json: string): boolean => {
    try {
      const data = JSON.parse(json) as Partial<Persisted>;
      if (!data || typeof data !== 'object' || (!data.watchlist && !data.settings && !Array.isArray(data.addons))) return false;
      setState({
        settings: { ...DEFAULT_SETTINGS, ...(data.settings || {}) },
        addons: Array.isArray(data.addons) ? data.addons.filter((a) => a && a.manifest && a.url) : [],
        watchlist: data.watchlist || {},
        favorites: data.favorites || {},
        progress: data.progress || {},
        history: Array.isArray(data.history) ? data.history : [],
      });
      return true;
    } catch {
      return false;
    }
  }, []);

  const resetAll = useCallback(() => {
    try { localStorage.removeItem(STORAGE_KEY); } catch { /* ignore */ }
    setState(EMPTY);
  }, []);

  const enabledAddons = useMemo(() => state.addons.filter((a) => a.enabled), [state.addons]);

  const openDetails = useCallback((meta: Pick<MetaItem, 'type' | 'id'> & Partial<MetaItem>) => {
    setDetails({ type: meta.type, id: meta.id, seed: meta.name ? (meta as MetaItem) : undefined });
  }, []);

  const value: Store = {
    ...state,
    enabledAddons,
    details,
    playing,
    toasts,
    toast,
    dismissToast,
    openDetails,
    closeDetails: () => setDetails(null),
    startPlayback: (payload) => setPlaying(payload),
    clearPlayback: () => setPlaying(null),
    installAddon,
    removeAddon,
    toggleAddon,
    toggleWatchlist,
    toggleFavorite,
    saveProgress,
    markWatched,
    removeProgress,
    clearHistory,
    updateSettings,
    pushRecentSearch,
    clearRecentSearches,
    exportData,
    importData,
    resetAll,
  };

  return <StoreContext.Provider value={value}>{children}</StoreContext.Provider>;
}

export function useStore(): Store {
  const ctx = useContext(StoreContext);
  if (!ctx) throw new Error('useStore must be used inside StoreProvider');
  return ctx;
}
