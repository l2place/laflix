import { useState } from 'react';
import {
  Activity,
  AlertTriangle,
  Loader2,
  RefreshCw,
  SlidersHorizontal,
  Trash2,
} from 'lucide-react';
import { ApiError, errorMessage } from '@/lib/api';
import { relativeTime } from '@/lib/utils';
import { Badge } from '@/components/ui/Badge';
import { Button } from '@/components/ui/Button';
import { Modal } from '@/components/ui/Modal';
import { InlineNotice } from '@/components/ui/States';
import { Toggle } from '@/components/ui/Toggle';
import { toast } from '@/stores/uiStore';
import type { InstalledAddon } from '@/types/api';
import { AddonLogo } from './AddonLogo';
import {
  addonStatusInfo,
  formatCatalogSummary,
  manifestCatalogNames,
  manifestResourceNames,
} from './addonUtils';
import {
  useCheckHealth,
  useInstallAddon,
  useRemoveAddon,
  useUpdateAddon,
} from './useAddonActions';

/**
 * Full-width installed add-on panel: identity, health state, declared
 * capabilities, stored permissions and the per-add-on actions row.
 */
export function InstalledAddonCard({
  addon,
  onConfigure,
}: {
  addon: InstalledAddon;
  onConfigure: () => void;
}) {
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [latencyMs, setLatencyMs] = useState<number | null>(null);

  const update = useUpdateAddon();
  const health = useCheckHealth({
    onSuccess: (result) => setLatencyMs(result.latencyMs),
  });
  const reinstall = useInstallAddon({
    silentError: true,
    onError: (err) => {
      if (err instanceof ApiError && err.code === 'conflict') {
        toast('Already up to date', 'info');
      } else {
        toast(errorMessage(err), 'error');
      }
    },
  });
  const remove = useRemoveAddon({
    onSuccess: () => setConfirmOpen(false),
  });

  const status = addonStatusInfo(addon.status);
  const resourceNames = manifestResourceNames(addon.manifest);
  const types = addon.manifest?.types ?? [];
  const catalogSummary = formatCatalogSummary(manifestCatalogNames(addon.manifest?.catalogs));

  const networkAllowed = addon.permissions?.network !== false;
  const allowedResources = addon.permissions?.allowedResources ?? [];
  const resourcesSummary = allowedResources.length === 0 ? 'All' : allowedResources.join(', ');
  const configKeyCount = Object.keys(addon.config ?? {}).length;

  const installedRelative = relativeTime(addon.installedAt);
  const checkedRelative = addon.lastCheckedAt ? relativeTime(addon.lastCheckedAt) : '';
  const showError =
    Boolean(addon.lastError) && (addon.status === 'unreachable' || addon.status === 'degraded');
  const showLatency = latencyMs !== null && addon.status === 'connected';

  const handleToggle = (next: boolean) => {
    update.mutate({
      id: addon.id,
      patch: { enabled: next },
      successMessage: `${addon.name} ${next ? 'enabled' : 'disabled'}`,
    });
  };

  return (
    <article className="rounded-xl border border-white/[0.06] bg-ink-card p-4 transition-colors duration-200 hover:border-white/[0.12] sm:p-5">
      {/* Top row: identity + enable switch */}
      <div className="flex items-start gap-3 sm:gap-4">
        <AddonLogo src={addon.logo} name={addon.name} />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1.5">
            <h3 className="font-display text-[1.05rem] font-bold leading-tight tracking-[-0.01em] text-white">
              {addon.name}
            </h3>
            <Badge tone="muted">v{addon.version}</Badge>
            <Badge tone={status.tone}>{status.label}</Badge>
          </div>
          {addon.description ? (
            <p className="mt-2 text-sm leading-relaxed text-copy-secondary">{addon.description}</p>
          ) : null}
        </div>
        <div className="flex shrink-0 items-center gap-2 pt-0.5">
          {update.isPending ? (
            <Loader2 className="h-4 w-4 animate-spin text-copy-muted" aria-hidden="true" />
          ) : null}
          <Toggle
            checked={addon.enabled}
            onChange={handleToggle}
            disabled={update.isPending}
            label={`${addon.enabled ? 'Disable' : 'Enable'} ${addon.name}`}
          />
        </div>
      </div>

      {/* Manifest URL + meta */}
      <div className="mt-3 space-y-1.5">
        <p
          className="truncate font-mono text-xs text-copy-muted"
          title={addon.manifestUrl}
        >
          {addon.manifestUrl}
        </p>
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-copy-muted">
          <span>Installed {installedRelative || 'recently'}</span>
          <span aria-hidden="true">·</span>
          <span>Checked {checkedRelative || 'never'}</span>
          {showLatency ? (
            <>
              <span aria-hidden="true">·</span>
              <span className="text-copy-secondary">{latencyMs} ms</span>
            </>
          ) : null}
        </div>
      </div>

      {showError && addon.lastError ? (
        <InlineNotice tone="error" className="mt-3 py-2 text-xs">
          <AlertTriangle className="mt-px h-4 w-4 shrink-0" aria-hidden="true" />
          <span className="min-w-0 break-words">{addon.lastError}</span>
        </InlineNotice>
      ) : null}

      {/* Declared resources, media types and catalogs */}
      <div className="mt-3.5 flex flex-wrap items-center gap-1.5">
        {resourceNames.map((name) => (
          <Badge key={`res-${name}`} tone="muted">
            {name}
          </Badge>
        ))}
        {types.map((type) => (
          <Badge key={`type-${type}`} tone="outline">
            {type}
          </Badge>
        ))}
        {catalogSummary ? (
          <span
            className="ml-0.5 text-xs text-copy-muted"
            title={manifestCatalogNames(addon.manifest?.catalogs).join(', ')}
          >
            {catalogSummary}
          </span>
        ) : null}
      </div>

      {/* Permissions + config summary */}
      <div className="mt-3 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-copy-muted">
        <span>
          Network:{' '}
          <span className={networkAllowed ? 'text-copy-secondary' : 'text-[#ff8b90]'}>
            {networkAllowed ? 'allowed' : 'blocked'}
          </span>
        </span>
        <span aria-hidden="true">·</span>
        <span>
          Resources: <span className="text-copy-secondary">{resourcesSummary}</span>
        </span>
        {configKeyCount > 0 ? (
          <>
            <span aria-hidden="true">·</span>
            <span>
              Config: <span className="text-copy-secondary">{configKeyCount} {configKeyCount === 1 ? 'key' : 'keys'}</span>
            </span>
          </>
        ) : null}
      </div>

      {/* Actions */}
      <div className="mt-4 flex flex-wrap items-center gap-2 border-t border-white/[0.06] pt-4">
        <Button
          variant="secondary"
          size="sm"
          icon={<Activity className="h-3.5 w-3.5" aria-hidden="true" />}
          loading={health.isPending}
          onClick={() => {
            setLatencyMs(null);
            health.mutate({ id: addon.id, name: addon.name });
          }}
        >
          Check health
        </Button>
        <Button
          variant="secondary"
          size="sm"
          icon={<SlidersHorizontal className="h-3.5 w-3.5" aria-hidden="true" />}
          onClick={onConfigure}
        >
          Configure
        </Button>
        <Button
          variant="ghost"
          size="sm"
          icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}
          loading={reinstall.isPending}
          onClick={() => reinstall.mutate(addon.manifestUrl)}
        >
          Reinstall / Update
        </Button>
        <Button
          variant="danger"
          size="sm"
          className="sm:ml-auto"
          icon={<Trash2 className="h-3.5 w-3.5" aria-hidden="true" />}
          onClick={() => setConfirmOpen(true)}
        >
          Remove
        </Button>
      </div>

      <Modal
        open={confirmOpen}
        onClose={() => {
          if (!remove.isPending) setConfirmOpen(false);
        }}
        title={`Remove ${addon.name}?`}
        size="sm"
        footer={
          <>
            <Button
              variant="secondary"
              disabled={remove.isPending}
              onClick={() => setConfirmOpen(false)}
            >
              Cancel
            </Button>
            <Button
              variant="danger"
              loading={remove.isPending}
              icon={<Trash2 className="h-4 w-4" aria-hidden="true" />}
              onClick={() => remove.mutate({ id: addon.id, name: addon.name })}
            >
              Remove
            </Button>
          </>
        }
      >
        <p className="text-sm leading-relaxed text-copy-secondary">
          Its catalogs, streams and subtitles will disappear from LAFLIX. Your library stays
          untouched.
        </p>
      </Modal>
    </article>
  );
}
