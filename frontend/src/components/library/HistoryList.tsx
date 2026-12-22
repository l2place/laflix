import { Link } from 'react-router-dom';
import { ChevronRight, X } from 'lucide-react';
import type { WatchHistoryEntry } from '@/types/api';
import { Artwork } from '@/components/media/Artwork';
import { Badge } from '@/components/ui/Badge';
import { Skeleton } from '@/components/ui/States';
import { formatSeconds, relativeTime } from '@/lib/utils';

function startOfDay(date: Date): number {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
}

function dayKey(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return 'unknown';
  return `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`;
}

function dayLabel(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return 'Unknown date';
  const diffDays = Math.round((startOfDay(new Date()) - startOfDay(date)) / 86_400_000);
  if (diffDays === 0) return 'Today';
  if (diffDays === 1) return 'Yesterday';
  return date.toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' });
}

function episodeLabel(entry: WatchHistoryEntry): string | null {
  const code =
    entry.season !== null && entry.episode !== null
      ? `S${String(entry.season).padStart(2, '0')}E${String(entry.episode).padStart(2, '0')}`
      : entry.episodeId;
  if (code && entry.episodeTitle) return `${code} · ${entry.episodeTitle}`;
  return code ?? entry.episodeTitle ?? null;
}

interface HistoryGroup {
  key: string;
  label: string;
  timestamp: number;
  entries: WatchHistoryEntry[];
}

/** Group entries by local calendar day, newest day first; order inside a day is preserved. */
function groupByDay(entries: WatchHistoryEntry[]): HistoryGroup[] {
  const groups = new Map<string, HistoryGroup>();
  for (const entry of entries) {
    const key = dayKey(entry.watchedAt);
    let group = groups.get(key);
    if (!group) {
      const date = new Date(entry.watchedAt);
      group = {
        key,
        label: dayLabel(entry.watchedAt),
        timestamp: Number.isNaN(date.getTime()) ? Number.NEGATIVE_INFINITY : startOfDay(date),
        entries: [],
      };
      groups.set(key, group);
    }
    group.entries.push(entry);
  }
  return Array.from(groups.values()).sort((a, b) => b.timestamp - a.timestamp);
}

export function HistoryList({
  entries,
  onRemove,
  pendingId = null,
}: {
  entries: WatchHistoryEntry[];
  onRemove: (entry: WatchHistoryEntry) => void;
  pendingId?: number | null;
}) {
  const groups = groupByDay(entries);

  return (
    <div className="space-y-7">
      {groups.map((group) => (
        <section key={group.key} aria-label={group.label}>
          <div className="mb-2.5 flex items-baseline gap-2">
            <h3 className="font-display text-sm font-bold uppercase tracking-[0.12em] text-copy-secondary">
              {group.label}
            </h3>
            <span className="text-[0.7rem] font-medium tabular-nums text-copy-muted">{group.entries.length}</span>
          </div>
          <ul className="space-y-2">
            {group.entries.map((entry) => {
              const detailHref = `/details/${encodeURIComponent(entry.mediaType)}/${encodeURIComponent(entry.mediaId)}`;
              const episode = episodeLabel(entry);
              const watchedAt = new Date(entry.watchedAt);
              const isPending = pendingId === entry.id;
              return (
                <li
                  key={entry.id}
                  className="flex items-center gap-3 rounded-xl border border-white/[0.06] bg-ink-card/70 p-2.5 transition-colors hover:border-white/[0.13] hover:bg-white/[0.035] sm:gap-4 sm:p-3"
                >
                  <Link
                    to={detailHref}
                    tabIndex={-1}
                    aria-hidden="true"
                    className="block w-14 shrink-0 overflow-hidden rounded-md ring-1 ring-white/[0.06]"
                  >
                    <Artwork
                      src={entry.poster}
                      alt=""
                      title={entry.title}
                      kind="poster"
                      className="aspect-[2/3] w-full"
                    />
                  </Link>

                  <div className="min-w-0 flex-1">
                    <Link
                      to={detailHref}
                      className="block truncate text-sm font-semibold text-white transition-colors hover:text-white/80"
                    >
                      {entry.title}
                    </Link>
                    {episode ? <p className="mt-0.5 truncate text-xs text-copy-secondary">{episode}</p> : null}
                    <div className="mt-1.5 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[0.72rem] text-copy-muted">
                      <time dateTime={entry.watchedAt} title={Number.isNaN(watchedAt.getTime()) ? undefined : watchedAt.toLocaleString()}>
                        {relativeTime(entry.watchedAt) || 'Recently'}
                      </time>
                      {entry.durationSeconds !== null && entry.durationSeconds > 0 ? (
                        <>
                          <span aria-hidden>·</span>
                          <span className="tabular-nums">{formatSeconds(entry.durationSeconds)}</span>
                        </>
                      ) : null}
                      <Badge tone={entry.completed ? 'success' : 'muted'}>
                        {entry.completed ? 'Completed' : 'In progress'}
                      </Badge>
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-1.5">
                    <Link
                      to={detailHref}
                      aria-label={`View details for ${entry.title}`}
                      title="View details"
                      className="inline-flex h-8 w-8 items-center justify-center rounded-full border border-white/10 bg-white/[0.03] text-copy-secondary transition-colors hover:border-white/25 hover:bg-white/10 hover:text-white"
                    >
                      <ChevronRight className="h-4 w-4" aria-hidden />
                    </Link>
                    <button
                      type="button"
                      aria-label={`Remove ${entry.title} from history`}
                      title="Remove from history"
                      disabled={isPending}
                      onClick={() => onRemove(entry)}
                      className="inline-flex h-8 w-8 items-center justify-center rounded-full border border-white/10 bg-white/[0.03] text-copy-secondary transition-colors hover:border-brand/40 hover:bg-brand/15 hover:text-[#ff6b72] disabled:pointer-events-none disabled:opacity-50"
                    >
                      <X className="h-4 w-4" aria-hidden />
                    </button>
                  </div>
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}

export function HistoryListSkeleton() {
  return (
    <div className="space-y-7" aria-hidden="true">
      {[0, 1].map((group) => (
        <div key={group} className="space-y-2.5">
          <Skeleton className="h-3.5 w-24" />
          {[0, 1, 2].map((row) => (
            <div
              key={row}
              className="flex items-center gap-4 rounded-xl border border-white/[0.06] bg-ink-card/70 p-3"
            >
              <Skeleton className="aspect-[2/3] w-14 shrink-0 rounded-md" />
              <div className="min-w-0 flex-1 space-y-2">
                <Skeleton className="h-3.5 w-2/5" />
                <Skeleton className="h-3 w-1/4" />
              </div>
              <Skeleton className="h-8 w-8 shrink-0 rounded-full" />
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}
