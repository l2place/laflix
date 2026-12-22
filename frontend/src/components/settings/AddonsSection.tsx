import { Link } from 'react-router-dom';
import { useQuery } from '@tanstack/react-query';
import { Puzzle } from 'lucide-react';
import { api, errorMessage } from '@/lib/api';
import { pluralize } from '@/lib/utils';
import type { Settings } from '@/types/api';
import { Button } from '@/components/ui/Button';
import { SelectInput, SettingRow } from '@/components/ui/Field';
import { Toggle } from '@/components/ui/Toggle';
import { Skeleton } from '@/components/ui/States';
import { withCurrent, type LabeledOption } from './constants';
import { SectionHeading, SettingsGroup } from './parts';

const HEALTH_INTERVAL_OPTIONS: LabeledOption[] = [
  { value: '30', label: 'Every 30 minutes' },
  { value: '60', label: 'Every hour' },
  { value: '120', label: 'Every 2 hours' },
  { value: '360', label: 'Every 6 hours' },
  { value: '1440', label: 'Every 24 hours' },
];

const PRIMARY_LINK =
  'inline-flex h-10 items-center justify-center gap-2 rounded-md bg-brand px-4 text-sm font-semibold text-white shadow-[0_10px_30px_-12px_rgba(229,9,20,0.8)] transition-colors hover:bg-brand-hover';
const OUTLINE_LINK =
  'inline-flex h-10 items-center justify-center gap-2 rounded-md border border-ink-line px-4 text-sm font-semibold text-white transition-colors hover:border-white/25 hover:bg-white/5';

export function AddonsSection({
  value,
  onChange,
}: {
  value: Settings['addons'];
  onChange: (next: Settings['addons']) => void;
}) {
  const addonsQuery = useQuery({
    queryKey: ['addons'],
    queryFn: api.addons.list,
    staleTime: 30_000,
  });

  const installed = addonsQuery.data;
  const enabledCount = installed?.filter((addon) => addon.enabled).length ?? 0;

  return (
    <div className="space-y-5">
      <SectionHeading
        title="Add-ons"
        description="Update checks, health monitoring and local network access."
      />

      <SettingsGroup
        title="Add-on maintenance"
        contentClassName="divide-y divide-white/[0.06]"
      >
        <SettingRow
          title="Check for updates automatically"
          description="Look for newer add-on versions when maintenance runs."
        >
          <Toggle
            checked={value.autoCheckUpdates}
            onChange={(next) => onChange({ ...value, autoCheckUpdates: next })}
            label="Check for updates automatically"
          />
        </SettingRow>
        <div className="py-3.5">
          <SelectInput
            label="Health check interval"
            hint="How often installed add-ons are checked in the background."
            value={String(value.healthCheckIntervalMinutes)}
            options={withCurrent(HEALTH_INTERVAL_OPTIONS, String(value.healthCheckIntervalMinutes))}
            onChange={(event) => {
              const parsed = Number(event.target.value);
              if (Number.isFinite(parsed)) onChange({ ...value, healthCheckIntervalMinutes: parsed });
            }}
            className="max-w-xs"
          />
        </div>
        <SettingRow
          title="Allow local network add-ons"
          description={
            <span>
              Allows add-ons hosted on localhost or your LAN. Only enable for add-ons you trust.{' '}
              <span className="text-warning">
                Applies after the backend restarts — the add-on HTTP client is created at startup.
              </span>
            </span>
          }
        >
          <Toggle
            checked={value.allowLocalNetworkAddons}
            onChange={(next) => onChange({ ...value, allowLocalNetworkAddons: next })}
            label="Allow local network add-ons"
          />
        </SettingRow>
      </SettingsGroup>

      <SettingsGroup
        title="Installed add-ons"
        description="Add-ons supply catalogs, metadata and streams. LAFLIX ships no content of its own."
        contentClassName="pt-4"
      >
        <div className="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
          <div className="min-w-0">
            {addonsQuery.isLoading ? (
              <div className="space-y-2" aria-busy="true" aria-label="Loading installed add-ons">
                <Skeleton className="h-7 w-32" />
                <Skeleton className="h-3 w-44" />
              </div>
            ) : addonsQuery.isError || !installed ? (
              <div className="space-y-1.5">
                <p className="text-sm font-medium text-white">Couldn&apos;t read installed add-ons</p>
                <p className="text-xs leading-relaxed text-copy-secondary">
                  {errorMessage(addonsQuery.error)}
                </p>
                <Button
                  variant="ghost"
                  size="sm"
                  icon={<Puzzle className="h-3.5 w-3.5" aria-hidden />}
                  onClick={() => void addonsQuery.refetch()}
                >
                  Retry
                </Button>
              </div>
            ) : (
              <>
                <p className="font-display text-2xl font-extrabold leading-none text-white">
                  {pluralize(installed.length, 'add-on')}
                </p>
                <p className="mt-1.5 text-xs text-copy-secondary">
                  {installed.length > 0
                    ? `${enabledCount} of ${installed.length} enabled`
                    : 'Install from the Add-on Store to bring in catalogs, metadata or streams.'}
                </p>
              </>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Link to="/addons" className={PRIMARY_LINK}>
              <Puzzle className="h-4 w-4" aria-hidden />
              Manage Add-ons
            </Link>
            <Link to="/addons?tab=installed" className={OUTLINE_LINK}>
              Installed add-ons
            </Link>
          </div>
        </div>
      </SettingsGroup>
    </div>
  );
}
