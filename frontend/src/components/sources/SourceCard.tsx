import type { ReactNode } from 'react';
import { CircleSlash, Loader2, Play, Sparkles, Users } from 'lucide-react';
import type { StreamCandidate } from '@/types/api';
import { Badge } from '@/components/ui/Badge';
import { cn, formatBytes, SOURCE_TYPE_LABEL } from '@/lib/utils';
import { availabilityDisplay, qualityText } from './sourceUtils';

interface MetaBadge {
  key: string;
  label: ReactNode;
}

function metaBadgesFor(source: StreamCandidate): MetaBadge[] {
  const badges: MetaBadge[] = [
    { key: 'type', label: SOURCE_TYPE_LABEL[source.sourceType] ?? source.sourceType },
  ];
  const quality = qualityText(source);
  const resolution = source.resolution?.trim();
  if (resolution && resolution.toLowerCase() !== (quality ?? '').toLowerCase()) {
    badges.push({ key: 'resolution', label: resolution });
  }
  const size = source.sizeBytes ? formatBytes(source.sizeBytes) : source.sizeText?.trim();
  if (size && size !== '—') badges.push({ key: 'size', label: size });
  if (source.language) badges.push({ key: 'lang', label: source.language });
  if (source.videoCodec) badges.push({ key: 'vcodec', label: source.videoCodec });
  if (source.audioCodec) badges.push({ key: 'acodec', label: source.audioCodec });
  if (source.seeders !== null) {
    badges.push({
      key: 'seeders',
      label: (
        <span className="inline-flex items-center gap-1">
          <Users className="h-3 w-3" aria-hidden />
          {source.seeders}
        </span>
      ),
    });
  }
  if (source.subtitles.length > 0) {
    badges.push({
      key: 'subs',
      label: `${source.subtitles.length} ${source.subtitles.length === 1 ? 'subtitle' : 'subtitles'}`,
    });
  }
  return badges;
}

export function SourceCard({
  source,
  best,
  disabled,
  starting,
  onSelect,
}: {
  source: StreamCandidate;
  best: boolean;
  disabled: boolean;
  starting: boolean;
  onSelect: (source: StreamCandidate) => void;
}) {
  const playable = source.compatibility === 'supported';
  const availability = availabilityDisplay(source.availability);
  const quality = qualityText(source);
  const badges = metaBadgesFor(source);

  const header = (
    <div className="min-w-0 flex-1">
      <div className="flex flex-wrap items-center gap-x-2 gap-y-1.5">
        {best ? (
          <Badge tone="brand" className="gap-1 px-2 py-1 text-[0.62rem]">
            <Sparkles className="h-3 w-3" aria-hidden />
            Best match
          </Badge>
        ) : null}
        {quality ? (
          <Badge tone="outline" className="px-2 py-1 text-[0.66rem]">
            {quality}
          </Badge>
        ) : null}
        <span className="truncate text-[0.7rem] font-semibold uppercase tracking-[0.14em] text-copy-muted">
          {source.providerName}
        </span>
      </div>

      <p className="mt-2 line-clamp-2 break-words text-[0.95rem] font-semibold leading-snug text-white">
        {source.title}
      </p>
      {source.description ? (
        <p className="mt-1 line-clamp-2 break-words text-[0.8rem] leading-relaxed text-copy-secondary">
          {source.description}
        </p>
      ) : null}

      <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
        {badges.map((badge) => (
          <span
            key={badge.key}
            className="inline-flex items-center gap-1 rounded border border-white/[0.07] bg-white/[0.04] px-1.5 py-1 text-[0.68rem] font-medium leading-none text-white/75"
          >
            {badge.label}
          </span>
        ))}
      </div>
    </div>
  );

  const statusColumn = (
    <div className="flex shrink-0 flex-col items-end justify-between gap-3 self-stretch sm:w-[152px]">
      <div
        className="flex items-center gap-1.5 text-[0.72rem] font-medium"
        title={availability.title}
      >
        <span className={cn('h-1.5 w-1.5 rounded-full', availability.dotClass)} aria-hidden />
        <span className={availability.textClass}>{availability.label}</span>
      </div>

      {playable ? (
        <span
          className={cn(
            'inline-flex h-9 items-center gap-1.5 rounded-md px-4 text-[0.82rem] font-semibold transition-colors',
            best
              ? 'bg-brand text-white'
              : 'bg-white/10 text-white group-hover/src:bg-white group-hover/src:text-ink',
          )}
        >
          {starting ? (
            <Loader2 className="h-3.5 w-3.5 animate-spin" aria-hidden />
          ) : (
            <Play className="h-3.5 w-3.5 fill-current" aria-hidden />
          )}
          {starting ? 'Starting' : 'Play'}
        </span>
      ) : (
        <div className="flex flex-col items-end gap-1.5">
          <button
            type="button"
            disabled
            className="inline-flex h-9 cursor-not-allowed items-center gap-1.5 rounded-md border border-white/10 bg-white/[0.04] px-3.5 text-[0.82rem] font-semibold text-copy-muted"
          >
            <CircleSlash className="h-3.5 w-3.5" aria-hidden />
            Not playable
          </button>
          {source.compatibilityNote ? (
            <p className="max-w-[180px] text-right text-[0.7rem] leading-snug text-copy-muted">
              {source.compatibilityNote}
            </p>
          ) : null}
        </div>
      )}
    </div>
  );

  if (playable) {
    return (
      <button
        type="button"
        data-focusable="true"
        disabled={disabled}
        aria-label={`Play ${source.title} from ${source.providerName}${quality ? ` in ${quality}` : ''}`}
        onClick={() => onSelect(source)}
        className={cn(
          'group/src flex w-full gap-3 rounded-xl border p-3.5 text-left transition-all duration-200 sm:gap-4 sm:p-4',
          'disabled:cursor-not-allowed disabled:opacity-60',
          best
            ? 'border-brand/60 bg-brand/[0.06] shadow-[0_0_0_1px_rgba(229,9,20,0.2),0_18px_40px_-26px_rgba(229,9,20,0.55)] hover:border-brand/80 hover:bg-brand/[0.1]'
            : 'border-white/[0.07] bg-white/[0.025] hover:border-white/20 hover:bg-white/[0.05]',
        )}
      >
        {header}
        {statusColumn}
      </button>
    );
  }

  return (
    <div className="flex w-full gap-3 rounded-xl border border-white/[0.05] bg-white/[0.015] p-3.5 opacity-85 sm:gap-4 sm:p-4">
      {header}
      {statusColumn}
    </div>
  );
}
