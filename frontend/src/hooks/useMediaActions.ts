import { useMutation } from '@tanstack/react-query';
import { api, errorMessage } from '@/lib/api';
import { mediaRefFrom } from '@/lib/utils';
import { toast } from '@/stores/uiStore';
import { useInvalidateLibrary } from '@/hooks/useSettings';
import type { MediaSummary } from '@/types/api';

type MediaLike = Pick<MediaSummary, 'id' | 'type' | 'name' | 'poster' | 'year' | 'releaseInfo' | 'addonId'>;

export function useToggleWatchlist() {
  const invalidate = useInvalidateLibrary();
  return useMutation({
    mutationFn: async ({ media, next }: { media: MediaLike; next: boolean }) => {
      if (next) {
        await api.library.addWatchlist(mediaRefFrom(media as MediaSummary));
      } else {
        await api.library.removeWatchlist(media.type, media.id);
      }
      return next;
    },
    onSuccess: (next, { media }) => {
      invalidate();
      toast(next ? `Added "${media.name}" to your watchlist` : `Removed "${media.name}" from your watchlist`, 'success');
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });
}

export function useToggleFavorite() {
  const invalidate = useInvalidateLibrary();
  return useMutation({
    mutationFn: async ({ media, next }: { media: MediaLike; next: boolean }) => {
      if (next) {
        await api.library.addFavorite(mediaRefFrom(media as MediaSummary));
      } else {
        await api.library.removeFavorite(media.type, media.id);
      }
      return next;
    },
    onSuccess: (next, { media }) => {
      invalidate();
      toast(next ? `Added "${media.name}" to favorites` : `Removed "${media.name}" from favorites`, 'success');
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });
}

export function useMarkWatched() {
  const invalidate = useInvalidateLibrary();
  return useMutation({
    mutationFn: async ({ media }: { media: MediaLike }) => {
      await api.library.markWatched(mediaRefFrom(media as MediaSummary));
    },
    onSuccess: (_data, { media }) => {
      invalidate();
      toast(`Marked "${media.name}" as watched`, 'success');
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });
}
