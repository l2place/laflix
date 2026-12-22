import { useMutation, useQueryClient } from '@tanstack/react-query';
import { api, errorMessage } from '@/lib/api';
import { toast } from '@/stores/uiStore';
import type { AddonConfigUpdate, AddonHealth, InstalledAddon } from '@/types/api';

const ADDON_DEPENDENT_KEYS = [
  'addons',
  'addons-registry',
  'home',
  'catalogs',
  'meta',
  'streams',
  'search',
  'discover',
  'catalog',
  'search-history',
] as const;

/**
 * Installing, configuring or removing an add-on changes what catalogs, meta,
 * streams and search results exist. One helper invalidates the whole surface.
 */
export function useInvalidateAddons() {
  const queryClient = useQueryClient();
  return () => {
    for (const key of ADDON_DEPENDENT_KEYS) {
      void queryClient.invalidateQueries({ queryKey: [key] });
    }
  };
}

interface InstallOptions {
  onSuccess?: (addon: InstalledAddon) => void;
  onError?: (err: unknown) => void;
  /** Caller handles the error (inline notice or custom toast). */
  silentError?: boolean;
}

export function useInstallAddon(options?: InstallOptions) {
  const invalidate = useInvalidateAddons();
  return useMutation({
    mutationFn: (manifestUrl: string) => api.addons.install(manifestUrl),
    onSuccess: (addon) => {
      toast(`Installed ${addon.name} v${addon.version}`, 'success');
      invalidate();
      options?.onSuccess?.(addon);
    },
    onError: (err) => {
      options?.onError?.(err);
      if (!options?.silentError) toast(errorMessage(err), 'error');
    },
  });
}

export interface UpdateAddonVariables {
  id: string;
  patch: AddonConfigUpdate;
  successMessage?: string;
}

interface UpdateOptions {
  onSuccess?: (addon: InstalledAddon) => void;
  onError?: (err: unknown) => void;
  silentError?: boolean;
}

export function useUpdateAddon(options?: UpdateOptions) {
  const invalidate = useInvalidateAddons();
  return useMutation({
    mutationFn: ({ id, patch }: UpdateAddonVariables) => api.addons.update(id, patch),
    onSuccess: (addon, variables) => {
      toast(variables.successMessage ?? `Updated ${addon.name}`, 'success');
      invalidate();
      options?.onSuccess?.(addon);
    },
    onError: (err) => {
      options?.onError?.(err);
      if (!options?.silentError) toast(errorMessage(err), 'error');
    },
  });
}

interface RemoveOptions {
  onSuccess?: () => void;
  onError?: (err: unknown) => void;
  silentError?: boolean;
}

export function useRemoveAddon(options?: RemoveOptions) {
  const invalidate = useInvalidateAddons();
  return useMutation({
    mutationFn: ({ id }: { id: string; name: string }) => api.addons.remove(id),
    onSuccess: (_result, variables) => {
      toast(`Removed ${variables.name}`, 'info');
      invalidate();
      options?.onSuccess?.();
    },
    onError: (err) => {
      options?.onError?.(err);
      if (!options?.silentError) toast(errorMessage(err), 'error');
    },
  });
}

interface CheckHealthOptions {
  onSuccess?: (health: AddonHealth) => void;
  onError?: (err: unknown) => void;
  silentError?: boolean;
}

export function useCheckHealth(options?: CheckHealthOptions) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id }: { id: string; name: string }) => api.addons.health(id),
    onSuccess: (health, variables) => {
      // A health probe only touches the installed record; the registry is unaffected.
      void queryClient.invalidateQueries({ queryKey: ['addons'] });
      if (health.status === 'disabled') {
        toast(`${variables.name} is disabled`, 'info');
      } else if (health.healthy) {
        const latency = health.latencyMs !== null ? ` · ${health.latencyMs} ms` : '';
        toast(`${variables.name} healthy${latency}`, 'success');
      } else {
        toast(`${variables.name} unreachable`, 'error');
      }
      options?.onSuccess?.(health);
    },
    onError: (err) => {
      options?.onError?.(err);
      if (!options?.silentError) toast(errorMessage(err), 'error');
    },
  });
}

export function useCheckAllHealth() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => api.addons.healthAll(),
    onSuccess: (results) => {
      void queryClient.invalidateQueries({ queryKey: ['addons'] });
      const total = results.length;
      const healthy = results.filter((entry) => entry.healthy).length;
      const unreachable = results.filter((entry) => entry.status === 'unreachable').length;
      toast(
        `${total} checked · ${healthy} healthy · ${unreachable} unreachable`,
        unreachable > 0 ? 'error' : total > 0 ? 'success' : 'info',
      );
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });
}
