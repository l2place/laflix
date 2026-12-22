import { Loader2 } from 'lucide-react';
import { Skeleton } from '@/components/ui/States';
import type { RegistryAddon } from '@/types/api';
import { RegistryAddonCard } from './RegistryAddonCard';

export function RegistryAddonGrid({ items }: { items: RegistryAddon[] }) {
  return (
    <div className="grid gap-4 xl:grid-cols-2">
      {items.map((item) => (
        <RegistryAddonCard key={`${item.source}:${item.manifestUrl}`} item={item} />
      ))}
    </div>
  );
}

/** Six-card shimmer grid with the live-manifest notice above it. */
export function RegistryLoadingGrid() {
  return (
    <div aria-busy="true" aria-live="polite">
      <div className="mb-4 flex items-center gap-2 text-sm text-copy-secondary">
        <Loader2 className="h-4 w-4 animate-spin text-brand" aria-hidden="true" />
        <span>Checking live add-on manifests…</span>
      </div>
      <div className="grid gap-4 xl:grid-cols-2">
        {Array.from({ length: 6 }).map((_, index) => (
          <div key={index} className="rounded-xl border border-white/[0.06] bg-ink-card p-5">
            <div className="flex items-start gap-3">
              <Skeleton className="h-11 w-11 rounded-lg" />
              <div className="flex-1 space-y-2">
                <Skeleton className="h-4 w-1/2" />
                <Skeleton className="h-3 w-1/3" />
              </div>
            </div>
            <div className="mt-4 space-y-2">
              <Skeleton className="h-3 w-full" />
              <Skeleton className="h-3 w-4/5" />
              <Skeleton className="h-3 w-2/3" />
            </div>
            <div className="mt-4 flex gap-2">
              <Skeleton className="h-5 w-16 rounded" />
              <Skeleton className="h-5 w-14 rounded" />
              <Skeleton className="h-5 w-20 rounded" />
            </div>
            <div className="mt-5 flex items-center justify-between border-t border-white/[0.06] pt-4">
              <Skeleton className="h-3 w-20" />
              <Skeleton className="h-8 w-24 rounded-md" />
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
