import type { ReactNode } from 'react';
import { ExternalLink, Youtube } from 'lucide-react';
import type { MetaDetail } from '@/types/api';
import { formatRuntime, isValidHttpUrl, mediaYear } from '@/lib/utils';
import { mediaTypeLabel } from './episodeUtils';

function SectionTitle({ children, eyebrow }: { children: ReactNode; eyebrow?: string }) {
  return (
    <div className="mb-4">
      {eyebrow ? <p className="eyebrow mb-1">{eyebrow}</p> : null}
      <h2 className="font-display text-xl font-bold tracking-[-0.01em] text-white sm:text-2xl">
        {children}
      </h2>
    </div>
  );
}

export function SynopsisSection({ description }: { description: string }) {
  const text = description.trim();
  if (!text) return null;
  return (
    <section aria-label="Synopsis">
      <SectionTitle>Synopsis</SectionTitle>
      <p className="max-w-4xl text-[0.95rem] leading-relaxed text-copy-secondary sm:text-base sm:leading-7">
        {text}
      </p>
    </section>
  );
}

export function CastSection({ cast }: { cast: string[] }) {
  const names = cast.map((name) => name.trim()).filter(Boolean);
  if (names.length === 0) return null;
  return (
    <section aria-label="Cast">
      <SectionTitle>Cast</SectionTitle>
      <div className="flex flex-wrap gap-2">
        {names.map((name, index) => (
          <span
            key={`${name}-${index}`}
            className="rounded-full border border-white/[0.08] bg-white/[0.04] px-3.5 py-1.5 text-sm text-white/85"
          >
            {name}
          </span>
        ))}
      </div>
    </section>
  );
}

export function CreditsGrid({
  media,
}: {
  media: Pick<MetaDetail, 'director' | 'writer' | 'country' | 'awards'>;
}) {
  const items: { label: string; value: string }[] = [];
  const directors = media.director.filter(Boolean);
  const writers = media.writer.filter(Boolean);
  if (directors.length > 0) items.push({ label: 'Director', value: directors.join(', ') });
  if (writers.length > 0) items.push({ label: 'Writer', value: writers.join(', ') });
  if (media.country?.trim()) items.push({ label: 'Country', value: media.country.trim() });
  if (media.awards?.trim()) items.push({ label: 'Awards', value: media.awards.trim() });
  if (items.length === 0) return null;

  return (
    <section aria-label="Production credits">
      <SectionTitle>Production</SectionTitle>
      <dl className="grid gap-x-8 gap-y-5 rounded-xl border border-white/[0.06] bg-white/[0.02] p-5 sm:grid-cols-2 lg:grid-cols-4">
        {items.map((item) => (
          <div key={item.label} className="min-w-0">
            <dt className="eyebrow">{item.label}</dt>
            <dd className="mt-1.5 text-sm leading-relaxed text-white/90">{item.value}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

export function TrailersSection({ ids }: { ids: string[] }) {
  const cleanIds = ids.map((id) => id.trim()).filter(Boolean);
  if (cleanIds.length === 0) return null;
  return (
    <section aria-label="Trailers">
      <SectionTitle>Trailers</SectionTitle>
      <div className="flex flex-wrap gap-2.5">
        {cleanIds.map((id, index) => (
          <a
            key={`${id}-${index}`}
            href={`https://www.youtube.com/watch?v=${encodeURIComponent(id)}`}
            target="_blank"
            rel="noopener noreferrer"
            data-focusable="true"
            className="group inline-flex items-center gap-2.5 rounded-lg border border-white/[0.08] bg-white/[0.03] px-4 py-2.5 text-sm font-medium text-white transition-colors hover:border-white/20 hover:bg-white/[0.07]"
          >
            <Youtube className="h-4 w-4 shrink-0 text-brand" aria-hidden />
            <span>Watch trailer{cleanIds.length > 1 ? ` ${index + 1}` : ''}</span>
            <ExternalLink
              className="h-3.5 w-3.5 shrink-0 text-copy-muted transition-all group-hover:translate-x-0.5 group-hover:text-white"
              aria-hidden
            />
          </a>
        ))}
      </div>
    </section>
  );
}

export function DetailsInfoCard({ media }: { media: MetaDetail }) {
  const year = mediaYear(media);
  const release = media.releaseInfo?.trim() || year || null;
  const runtime = formatRuntime(media.runtime) ?? media.runtime?.trim() ?? null;
  const website = media.website?.trim() && isValidHttpUrl(media.website.trim()) ? media.website.trim() : null;
  const sources = media.sources.map((source) => source.trim()).filter(Boolean);

  const rows: { label: string; value: ReactNode }[] = [];
  if (release) rows.push({ label: 'Release', value: release });
  if (runtime) rows.push({ label: 'Runtime', value: runtime });
  rows.push({ label: 'Type', value: mediaTypeLabel(media.type) });
  rows.push({ label: 'Genres', value: media.genres.length > 0 ? media.genres.join(' · ') : '—' });
  if (media.country?.trim()) rows.push({ label: 'Country', value: media.country.trim() });
  if (website) {
    rows.push({
      label: 'Website',
      value: (
        <a
          href={website}
          target="_blank"
          rel="noopener noreferrer"
          className="inline-flex items-center gap-1 text-white underline decoration-white/25 underline-offset-2 transition-colors hover:decoration-white"
        >
          Visit website
          <ExternalLink className="h-3 w-3" aria-hidden />
        </a>
      ),
    });
  }

  return (
    <aside aria-label="Title details" className="min-w-0">
      <SectionTitle>Details</SectionTitle>
      <div className="rounded-xl border border-white/[0.06] bg-white/[0.02] p-5">
        <dl className="space-y-3.5">
          {rows.map((row) => (
            <div
              key={row.label}
              className="flex items-start justify-between gap-4 border-b border-white/[0.05] pb-3.5 last:border-b-0 last:pb-0"
            >
              <dt className="shrink-0 text-[0.7rem] font-semibold uppercase tracking-[0.16em] text-copy-muted">
                {row.label}
              </dt>
              <dd className="min-w-0 break-words text-right text-sm text-white/90">{row.value}</dd>
            </div>
          ))}
        </dl>
        {sources.length > 0 ? (
          <p className="mt-4 border-t border-white/[0.05] pt-4 text-xs leading-relaxed text-copy-muted">
            Metadata via {sources.join(', ')}
          </p>
        ) : null}
      </div>
    </aside>
  );
}
