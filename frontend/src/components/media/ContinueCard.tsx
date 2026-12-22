import { Link } from 'react-router-dom';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { Play, X } from 'lucide-react';
import type { MediaSummary } from '@/types/api';
import { Artwork } from './Artwork';
import { cn, errorToMessage, formatSeconds } from '@/lib/utils';
import { api, errorMessage } from '@/lib/api';
import { toast } from '@/stores/uiStore';
import { useInvalidateLibrary } from '@/hooks/useSettings';

/**
 * Continue-watching card: landscape thumbnail, progress bar and a resume
 * affordance that carries the saved episode + position into the detail page.
 */
export function ContinueCard({ media, className }: { media: MediaSummary; className?: string }) {
  const queryClient = useQueryClient();
  const invalidate = useInvalidateLibrary();
  const progress = media.progress;
  const pct = progress ? Math.round(progress.percentage * 100) : 0;
  const remaining = progress ? Math.max(0, (progress.durationSeconds || 0) - (progress.positionSeconds || 0)) : 0;
  const episodeLabel =
    progress && progress.season !== null && progress.episode !== null && progress.season > 0
      ? `S${progress.season} · E${progress.episode}`
      : progress?.episodeId
        ? progress.episodeId
        : null;

  const remove = useMutation({
    mutationFn: () => api.library.deleteProgress(media.type, media.id),
    onSuccess: () => {
      invalidate();
      void queryClient.invalidateQueries({ queryKey: ['home'] });
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const params = new URLSearchParams({ play: '1', resume: '1' });
  if (progress?.episodeId) params.set('episode', progress.episodeId);
  const href = `/details/${media.type}/${encodeURIComponent(media.id)}?${params.toString()}`;

  return (
    <div
      className={cn(
        'group/cont relative aspect-video overflow-hidden rounded-lg bg-ink-card shadow-card ring-1 ring-white/[0.06] transition-all duration-300 ease-cinema hover:z-10 hover:shadow-lift hover:ring-white/15 md:hover:scale-[1.035] md:focus-within:scale-[1.035]',
        className,
      )}
    >
      <Artwork
        src={media.background ?? media.poster}
        alt={media.name}
        title={media.name}
        kind="backdrop"
        className="absolute inset-0 h-full w-full"
        imgClassName="md:group-hover/cont:brightness-[0.62]"
      />
      <div className="absolute inset-0 bg-gradient-to-t from-black/95 via-black/30 to-transparent" />
      <Link to={href} data-focusable="true" aria-label={`Resume ${media.name}`} className="absolute inset-0 z-10">
        <span className="sr-only">Resume {media.name}</span>
      </Link>

      <button
        type="button"
        aria-label={`Remove ${media.name} from Continue Watching`}
        disabled={remove.isPending}
        onClick={() => remove.mutate()}
        className="absolute right-2.5 top-2.5 z-30 inline-flex h-7 w-7 items-center justify-center rounded-full border border-white/20 bg-black/60 text-white opacity-100 backdrop-blur transition-all hover:bg-white hover:text-ink md:opacity-0 md:group-hover/cont:opacity-100 md:group-focus-within/cont:opacity-100"
      >
        <X className="h-3.5 w-3.5" />
      </button>

      <div className="pointer-events-none absolute inset-x-0 bottom-0 z-20 p-3.5">
        <div className="flex items-end justify-between gap-3">
          <div className="min-w-0">
            <p className="text-[0.68rem] font-semibold uppercase tracking-[0.14em] text-white/60">
              {episodeLabel ?? 'Resume'}
            </p>
            <h3 className="mt-0.5 line-clamp-1 font-display text-[0.98rem] font-bold text-white">{media.name}</h3>
            <p className="mt-0.5 text-[0.72rem] text-white/65">
              {remaining > 60 ? `${formatSeconds(remaining)} left` : `${Math.max(1, pct)}% watched`}
            </p>
          </div>
          <span className="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-white text-ink shadow-lg md:scale-90 md:opacity-0 md:transition-all md:group-hover/cont:scale-100 md:group-hover/cont:opacity-100 md:group-focus-within/cont:opacity-100">
            <Play className="ml-0.5 h-4 w-4 fill-current" aria-hidden />
          </span>
        </div>
      </div>

      <div className="absolute inset-x-0 bottom-0 z-30 h-[3px] bg-white/20">
        <div className="h-full bg-brand" style={{ width: `${Math.max(3, Math.min(100, pct))}%` }} />
      </div>
    </div>
  );
}

export { errorToMessage };
