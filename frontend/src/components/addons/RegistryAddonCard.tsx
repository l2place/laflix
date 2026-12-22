import { useState } from 'react';
import { Check, Plus, WifiOff } from 'lucide-react';
import { errorMessage } from '@/lib/api';
import { cn, pluralize } from '@/lib/utils';
import { Badge } from '@/components/ui/Badge';
import { Button } from '@/components/ui/Button';
import type { RegistryAddon } from '@/types/api';
import { AddonLogo } from './AddonLogo';
import { addonSourceInfo, normalizeResourceNames } from './addonUtils';
import { useInstallAddon } from './useAddonActions';

/**
 * Registry listing card for Browse / Featured / Community. Every value shown
 * comes from the live registry response (verified manifest fetch).
 */
export function RegistryAddonCard({ item }: { item: RegistryAddon }) {
  const [installError, setInstallError] = useState<string | null>(null);

  const install = useInstallAddon({
    silentError: true,
    onSuccess: () => setInstallError(null),
    onError: (err) => setInstallError(errorMessage(err)),
  });

  const source = addonSourceInfo(item.source);
  const resources = normalizeResourceNames(item.resources);
  const types = item.types ?? [];
  const catalogCount = item.catalogs?.length ?? 0;

  const installedDisabled = item.installed && item.installedEnabled === false;

  return (
    <article className="flex flex-col rounded-xl border border-white/[0.06] bg-ink-card p-4 transition-all duration-200 hover:border-white/[0.14] hover:bg-[#1b1b1b] sm:p-5">
      {/* Header */}
      <div className="flex items-start gap-3">
        <AddonLogo src={item.logo} name={item.name} className="h-11 w-11" iconClassName="h-[18px] w-[18px]" />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1.5">
            <h3 className="min-w-0 break-words font-display text-[1rem] font-bold leading-tight tracking-[-0.01em] text-white">
              {item.name}
            </h3>
            <Badge tone="muted">v{item.version}</Badge>
            <Badge tone={source.tone}>{source.label}</Badge>
          </div>
          <p className="mt-1 truncate font-mono text-[0.68rem] text-copy-muted" title={item.manifestUrl}>
            {item.manifestUrl}
          </p>
        </div>
      </div>

      {/* Description */}
      {item.description ? (
        <p className="mt-3 line-clamp-3 text-sm leading-relaxed text-copy-secondary">
          {item.description}
        </p>
      ) : (
        <p className="mt-3 text-sm italic text-copy-muted">No description provided by this manifest.</p>
      )}

      {/* Capabilities */}
      <div className="mt-3.5 flex flex-wrap items-center gap-1.5">
        {resources.map((name) => (
          <Badge key={`res-${name}`} tone="muted">
            {name}
          </Badge>
        ))}
        {types.map((type) => (
          <Badge key={`type-${type}`} tone="outline">
            {type}
          </Badge>
        ))}
      </div>

      {/* Footer */}
      <div className="mt-auto pt-4">
        <div className="flex items-center justify-between gap-3 border-t border-white/[0.06] pt-4">
          <div className="min-w-0">
            {catalogCount > 0 ? (
              <span className="text-xs text-copy-muted" title={item.catalogs?.join(', ')}>
                {pluralize(catalogCount, 'catalog')}
              </span>
            ) : (
              <span className="text-xs text-copy-muted">No catalogs</span>
            )}
          </div>

          <div className="flex shrink-0 items-center gap-2">
            {item.installed ? (
              <button
                type="button"
                disabled
                title={installedDisabled ? 'Installed but currently disabled' : 'Already installed'}
                className={cn(
                  'inline-flex h-8 cursor-default items-center gap-1.5 rounded-md border border-white/10 bg-white/[0.04] px-3 text-[0.8rem] font-semibold',
                  installedDisabled ? 'text-copy-muted' : 'text-copy-secondary',
                )}
              >
                {installedDisabled ? null : (
                  <Check className="h-3.5 w-3.5 text-success" aria-hidden="true" />
                )}
                {installedDisabled ? 'Installed · disabled' : 'Installed'}
              </button>
            ) : !item.reachable ? (
              <span
                className="inline-flex"
                title={item.error ?? 'This add-on manifest could not be reached.'}
              >
                <Button
                  variant="secondary"
                  size="sm"
                  disabled
                  icon={<WifiOff className="h-3.5 w-3.5" aria-hidden="true" />}
                >
                  Unreachable
                </Button>
              </span>
            ) : (
              <Button
                variant="primary"
                size="sm"
                loading={install.isPending}
                icon={<Plus className="h-3.5 w-3.5" aria-hidden="true" />}
                onClick={() => {
                  setInstallError(null);
                  install.mutate(item.manifestUrl);
                }}
              >
                Install
              </Button>
            )}
          </div>
        </div>
      </div>

      {!item.installed && !item.reachable && item.error ? (
        <p className="mt-2 truncate text-xs text-[#ff8b90]" title={item.error}>
          {item.error}
        </p>
      ) : null}

      {installError ? (
        <p className="mt-2 break-words text-xs text-[#ff8b90]" role="alert">
          {installError}
        </p>
      ) : null}
    </article>
  );
}
