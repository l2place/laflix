import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { api, errorMessage } from '@/lib/api';
import { resolveTvMode, toast, useUiStore } from '@/stores/uiStore';
import type { Settings } from '@/types/api';

export const SETTINGS_KEY = ['settings'] as const;

export function useSettings() {
  return useQuery({
    queryKey: SETTINGS_KEY,
    queryFn: api.settings.get,
    staleTime: 5 * 60_000,
  });
}

/** Push appearance settings into CSS variables / body attributes. */
export function applyAppearance(settings: Settings | undefined) {
  if (typeof document === 'undefined') return;
  const ui = useUiStore.getState();
  if (!settings) return;
  const { appearance } = settings;
  const theme = appearance.theme === 'black' ? 'black' : 'dark';
  document.body.dataset.theme = theme;
  if (/^#[0-9a-fA-F]{6}$/.test(appearance.accentColor)) {
    document.documentElement.style.setProperty('--accent', appearance.accentColor);
  }
  const posterSize = appearance.posterSize === 'sm' || appearance.posterSize === 'lg' ? appearance.posterSize : 'md';
  ui.setPosterSize(posterSize);
  document.body.dataset.posterSize = posterSize;
  ui.setReduceMotion(Boolean(appearance.reduceMotion));
  ui.setShowTitlesOnCards(appearance.showTitlesOnCards !== false);
  ui.setTvPreference(appearance.tvMode === 'on' || appearance.tvMode === 'off' ? appearance.tvMode : 'auto');
  const tv = resolveTvMode(appearance.tvMode === 'on' || appearance.tvMode === 'off' ? appearance.tvMode : 'auto');
  ui.setTvMode(tv);
  document.body.dataset.tv = String(tv);
}

export function useSaveSettings() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (settings: Settings) => api.settings.save(settings),
    onSuccess: (saved) => {
      queryClient.setQueryData(SETTINGS_KEY, saved);
      applyAppearance(saved);
      toast('Settings saved', 'success');
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });
}

/** Invalidate everything that depends on user library state. */
export function useInvalidateLibrary() {
  const queryClient = useQueryClient();
  return () => {
    for (const key of ['home', 'meta', 'library', 'collections', 'search', 'catalog', 'discover', 'progress']) {
      void queryClient.invalidateQueries({ queryKey: [key] });
    }
  };
}
