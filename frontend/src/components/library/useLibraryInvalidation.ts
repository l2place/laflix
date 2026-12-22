import { useQueryClient } from '@tanstack/react-query';

/**
 * Invalidate the queries that read user library state after a mutation.
 * Extra cache roots (history, progress, ...) can be added per call.
 */
export function useLibraryInvalidation() {
  const queryClient = useQueryClient();
  return (extra: string[] = []) => {
    const keys = new Set(['library', 'home', 'collections', ...extra]);
    for (const key of keys) {
      void queryClient.invalidateQueries({ queryKey: [key] });
    }
  };
}
