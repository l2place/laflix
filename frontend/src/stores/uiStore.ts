import { create } from 'zustand';

export type TvModeSetting = 'auto' | 'on' | 'off';
export type ToastTone = 'info' | 'success' | 'error';

export interface Toast {
  id: number;
  message: string;
  tone: ToastTone;
}

interface UiState {
  /** Resolved TV mode (set by the settings bootstrap hook). */
  tvMode: boolean;
  setTvMode: (value: boolean) => void;
  /** Preference before resolution, useful for the settings toggle preview. */
  tvPreference: TvModeSetting;
  setTvPreference: (value: TvModeSetting) => void;
  reduceMotion: boolean;
  setReduceMotion: (value: boolean) => void;
  posterSize: 'sm' | 'md' | 'lg';
  setPosterSize: (value: 'sm' | 'md' | 'lg') => void;
  showTitlesOnCards: boolean;
  setShowTitlesOnCards: (value: boolean) => void;
  toasts: Toast[];
  pushToast: (message: string, tone?: ToastTone) => void;
  dismissToast: (id: number) => void;
  /** Global search overlay (opened by the nav search button / "/" key). */
  searchOpen: boolean;
  setSearchOpen: (open: boolean) => void;
}

let toastSeq = 0;

export const useUiStore = create<UiState>((set) => ({
  tvMode: false,
  setTvMode: (value) => set({ tvMode: value }),
  tvPreference: 'auto',
  setTvPreference: (value) => set({ tvPreference: value }),
  reduceMotion: false,
  setReduceMotion: (value) => set({ reduceMotion: value }),
  posterSize: 'md',
  setPosterSize: (value) => set({ posterSize: value }),
  showTitlesOnCards: true,
  setShowTitlesOnCards: (value) => set({ showTitlesOnCards: value }),
  toasts: [],
  pushToast: (message, tone = 'info') => {
    const id = ++toastSeq;
    set((state) => ({ toasts: [...state.toasts.slice(-3), { id, message, tone }] }));
    window.setTimeout(() => {
      set((state) => ({ toasts: state.toasts.filter((t) => t.id !== id) }));
    }, 4200);
  },
  dismissToast: (id) => set((state) => ({ toasts: state.toasts.filter((t) => t.id !== id) })),
  searchOpen: false,
  setSearchOpen: (open) => set({ searchOpen: open }),
}));

/** Imperative toast helper for use outside React components. */
export function toast(message: string, tone: ToastTone = 'info') {
  useUiStore.getState().pushToast(message, tone);
}

export function detectTvEnvironment(): boolean {
  if (typeof window === 'undefined') return false;
  const params = new URLSearchParams(window.location.search);
  if (params.get('tv') === '1') return true;
  if (params.get('tv') === '0') return false;
  const ua = navigator.userAgent || '';
  return /Android TV|GoogleTV|Google TV|BRAVIA|AFT[A-Z]|SmartTV|Smart-TV|HbbTV|NetCast|Tizen|webOS/i.test(ua);
}

export function resolveTvMode(setting: TvModeSetting): boolean {
  if (typeof window !== 'undefined') {
    const params = new URLSearchParams(window.location.search);
    if (params.get('tv') === '1') return true;
    if (params.get('tv') === '0') return false;
  }
  if (setting === 'on') return true;
  if (setting === 'off') return false;
  return detectTvEnvironment();
}
