import { useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Activity,
  Compass,
  Plus,
  Puzzle,
  RefreshCw,
  Search,
  ShieldCheck,
  Star,
  Users,
} from 'lucide-react';
import { api, errorMessage } from '@/lib/api';
import { toast } from '@/stores/uiStore';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/Button';
import { TextInput } from '@/components/ui/Field';
import { EmptyState, ErrorState, Skeleton } from '@/components/ui/States';
import { Tabs, type TabItem } from '@/components/ui/Tabs';
import { InstalledOnboarding } from '@/components/addons/InstalledOnboarding';
import { InstallUrlBar } from '@/components/addons/InstallUrlBar';
import { InstalledAddonCard } from '@/components/addons/InstalledAddonCard';
import { ConfigureAddonModal } from '@/components/addons/ConfigureAddonModal';
import { RegistryAddonGrid, RegistryLoadingGrid } from '@/components/addons/RegistryAddonGrid';
import {
  CINEMETA_URL,
  hasResource,
  manifestResourceNames,
  normalizeResourceNames,
} from '@/components/addons/addonUtils';
import { useCheckAllHealth, useInstallAddon } from '@/components/addons/useAddonActions';

type AddonTab = 'installed' | 'browse' | 'featured' | 'community';

type ResourceFilter = 'all' | 'catalog' | 'meta' | 'stream' | 'subtitles';

const RESOURCE_FILTERS: { value: ResourceFilter; label: string }[] = [
  { value: 'all', label: 'All' },
  { value: 'catalog', label: 'catalog' },
  { value: 'meta', label: 'meta' },
  { value: 'stream', label: 'stream' },
  { value: 'subtitles', label: 'subtitles' },
];

function parseTab(raw: string | null): AddonTab {
  return raw === 'browse' || raw === 'featured' || raw === 'community' ? raw : 'installed';
}

function Stat({ value, label }: { value: number; label: string }) {
  return (
    <div className="flex flex-col-reverse">
      <dt className="text-[0.68rem] font-semibold uppercase tracking-[0.12em] text-copy-muted">
        {label}
      </dt>
      <dd className="font-display text-lg font-bold leading-tight text-white">{value}</dd>
    </div>
  );
}

function InstalledSkeleton() {
  return (
    <div className="space-y-3.5" aria-busy="true" aria-label="Loading installed add-ons">
      {Array.from({ length: 3 }).map((_, index) => (
        <div key={index} className="rounded-xl border border-white/[0.06] bg-ink-card p-4 sm:p-5">
          <div className="flex items-start gap-4">
            <Skeleton className="h-12 w-12 rounded-lg" />
            <div className="min-w-0 flex-1 space-y-2">
              <Skeleton className="h-4 w-48 max-w-full" />
              <Skeleton className="h-3 w-72 max-w-full" />
              <Skeleton className="h-3 w-56 max-w-full" />
            </div>
            <Skeleton className="h-6 w-11 shrink-0 rounded-full" />
          </div>
          <div className="mt-4 flex flex-wrap gap-2">
            <Skeleton className="h-5 w-16 rounded" />
            <Skeleton className="h-5 w-14 rounded" />
            <Skeleton className="h-8 w-28 rounded-md" />
            <Skeleton className="h-8 w-24 rounded-md" />
          </div>
        </div>
      ))}
    </div>
  );
}

export default function AddonsPage() {
  const [searchParams, setSearchParams] = useSearchParams();
  const tab = parseTab(searchParams.get('tab'));

  const [configureId, setConfigureId] = useState<string | null>(null);
  const [browseSearch, setBrowseSearch] = useState('');
  const [resourceFilter, setResourceFilter] = useState<ResourceFilter>('all');

  const queryClient = useQueryClient();
  const [refreshingRegistry, setRefreshingRegistry] = useState(false);
  const refreshRegistry = async () => {
    if (refreshingRegistry) return;
    setRefreshingRegistry(true);
    try {
      const fresh = await api.addons.registry(true);
      queryClient.setQueryData(['addons-registry'], fresh);
    } catch (err) {
      toast(errorMessage(err), 'error');
    } finally {
      setRefreshingRegistry(false);
    }
  };

  const installedQuery = useQuery({
    queryKey: ['addons'],
    queryFn: api.addons.list,
  });

  const registryQuery = useQuery({
    queryKey: ['addons-registry'],
    queryFn: () => api.addons.registry(false),
    staleTime: 5 * 60_000,
    retry: 1,
    enabled: tab !== 'installed',
  });

  const healthAll = useCheckAllHealth();
  const cinemetaInstall = useInstallAddon();

  const setTab = (next: AddonTab) => {
    setSearchParams(
      (prev) => {
        const params = new URLSearchParams(prev);
        if (next === 'installed') params.delete('tab');
        else params.set('tab', next);
        return params;
      },
      { replace: true },
    );
  };

  const installed = installedQuery.data ?? [];
  const installedCount = installedQuery.data?.length;
  const enabledCount = installed.filter((addon) => addon.enabled).length;
  const catalogCapable = installed.filter(
    (addon) => addon.enabled && hasResource(manifestResourceNames(addon.manifest), 'catalog'),
  ).length;
  const streamCapable = installed.filter(
    (addon) => addon.enabled && hasResource(manifestResourceNames(addon.manifest), 'stream'),
  ).length;

  const registry = registryQuery.data;
  const registryItems = registry ?? [];
  const reachableItems = registryItems.filter((item) => item.reachable);
  const featuredItems = registryItems.filter(
    (item) => item.source === 'curated' || item.source === 'official',
  );
  const communityItems = registryItems.filter((item) => item.source === 'community');

  const configureAddon = configureId
    ? (installed.find((addon) => addon.id === configureId) ?? null)
    : null;

  const cinemetaInstalled = installed.some(
    (addon) =>
      addon.manifestUrl === CINEMETA_URL ||
      addon.id === 'com.cinemeta' ||
      addon.url.toLowerCase().includes('cinemeta'),
  );

  const normalizedSearch = browseSearch.trim().toLowerCase();
  const resourceCounts: Record<ResourceFilter, number> = {
    all: reachableItems.length,
    catalog: reachableItems.filter((item) =>
      hasResource(normalizeResourceNames(item.resources), 'catalog'),
    ).length,
    meta: reachableItems.filter((item) =>
      hasResource(normalizeResourceNames(item.resources), 'meta'),
    ).length,
    stream: reachableItems.filter((item) =>
      hasResource(normalizeResourceNames(item.resources), 'stream'),
    ).length,
    subtitles: reachableItems.filter((item) =>
      hasResource(normalizeResourceNames(item.resources), 'subtitles'),
    ).length,
  };

  const filteredBrowse = reachableItems.filter((item) => {
    if (resourceFilter !== 'all' && !hasResource(normalizeResourceNames(item.resources), resourceFilter)) {
      return false;
    }
    if (!normalizedSearch) return true;
    return `${item.name} ${item.description ?? ''}`.toLowerCase().includes(normalizedSearch);
  });

  const tabItems: TabItem<AddonTab>[] = [
    { value: 'installed', label: 'Installed', count: installedCount },
    { value: 'browse', label: 'Browse', count: registry ? reachableItems.length : undefined },
    { value: 'featured', label: 'Featured', count: registry ? featuredItems.length : undefined },
    { value: 'community', label: 'Community', count: registry ? communityItems.length : undefined },
  ];

  const renderInstalledBody = () => {
    if (installedQuery.isLoading) return <InstalledSkeleton />;
    if (installedQuery.isError) {
      return (
        <ErrorState
          title="Couldn't load installed add-ons"
          message={errorMessage(installedQuery.error)}
          onRetry={() => void installedQuery.refetch()}
        />
      );
    }
    if (installed.length === 0) {
      return <InstalledOnboarding onBrowse={() => setTab('browse')} />;
    }
    return (
      <div className="space-y-4">
        <div className="flex flex-col gap-4 rounded-xl border border-white/[0.06] bg-white/[0.02] p-4 sm:flex-row sm:items-center sm:justify-between sm:px-5">
          <dl className="grid grid-cols-2 gap-x-6 gap-y-3 sm:flex sm:flex-wrap sm:items-center sm:gap-x-10">
            <Stat value={installed.length} label="Installed" />
            <Stat value={enabledCount} label="Enabled" />
            <Stat value={catalogCapable} label="Catalog-capable" />
            <Stat value={streamCapable} label="Stream-capable" />
          </dl>
          <p className="text-xs leading-relaxed text-copy-muted sm:max-w-[17rem] sm:text-right">
            Catalog and stream capability count enabled add-ons that declare those resources.
          </p>
        </div>

        <div className="space-y-3.5">
          {installed.map((addon) => (
            <InstalledAddonCard
              key={addon.id}
              addon={addon}
              onConfigure={() => setConfigureId(addon.id)}
            />
          ))}
        </div>
      </div>
    );
  };

  const renderRegistryBody = () => {
    if (registryQuery.isLoading) return <RegistryLoadingGrid />;
    if (registryQuery.isError) {
      return (
        <ErrorState
          title="Couldn't load the add-on registry"
          message={errorMessage(registryQuery.error)}
          onRetry={() => void registryQuery.refetch()}
        />
      );
    }
    if (!registry) return null;

    if (tab === 'featured') {
      if (featuredItems.length === 0) {
        return (
          <EmptyState
            icon={Star}
            title="No featured add-ons available"
            description="No curated or official manifests were published in the live registry. Paste a manifest URL above to install any Stremio-compatible add-on directly."
          />
        );
      }
      return <RegistryAddonGrid items={featuredItems} />;
    }

    if (tab === 'community') {
      if (communityItems.length === 0) {
        return (
          <EmptyState
            icon={Users}
            title="No community listings yet"
            description="Community add-ons come from the add-on catalog of installed add-ons that expose one — Cinemeta, for example, publishes a community catalog once it is installed and enabled. Refresh the registry after adding a catalog add-on."
            action={
              <div className="flex flex-wrap items-center justify-center gap-2">
                {!cinemetaInstalled ? (
                  <Button
                    variant="primary"
                    loading={cinemetaInstall.isPending}
                    icon={<Plus className="h-4 w-4" aria-hidden="true" />}
                    onClick={() => cinemetaInstall.mutate(CINEMETA_URL)}
                  >
                    Install Cinemeta
                  </Button>
                ) : null}
                <Button
                  variant="secondary"
                  icon={<Compass className="h-4 w-4" aria-hidden="true" />}
                  onClick={() => setTab('browse')}
                >
                  Browse registry
                </Button>
              </div>
            }
          />
        );
      }
      return <RegistryAddonGrid items={communityItems} />;
    }

    // Browse tab
    if (reachableItems.length === 0) {
      return (
        <EmptyState
          icon={Puzzle}
          title="No registry add-ons returned"
          description="The live registry came back empty. You can still install any Stremio-compatible add-on from its manifest URL using the bar above."
        />
      );
    }

    return (
      <div className="space-y-5">
        <div className="flex flex-col gap-3 lg:flex-row lg:items-center lg:justify-between">
          <div className="w-full sm:max-w-sm">
            <TextInput
              leading={<Search className="h-4 w-4" aria-hidden="true" />}
              placeholder="Search add-ons by name or description"
              value={browseSearch}
              onChange={(event) => setBrowseSearch(event.target.value)}
              aria-label="Search registry add-ons"
              autoComplete="off"
              spellCheck={false}
            />
          </div>
          <div
            className="flex flex-wrap items-center gap-1.5"
            role="group"
            aria-label="Filter by resource"
          >
            {RESOURCE_FILTERS.map((filter) => {
              const active = resourceFilter === filter.value;
              return (
                <button
                  key={filter.value}
                  type="button"
                  aria-pressed={active}
                  onClick={() => setResourceFilter(filter.value)}
                  className={cn(
                    'inline-flex h-8 items-center gap-1.5 rounded-full border px-3 text-xs font-semibold transition-colors duration-200',
                    active
                      ? 'border-white/25 bg-white/[0.14] text-white'
                      : 'border-white/[0.08] bg-white/[0.03] text-copy-secondary hover:border-white/20 hover:text-white',
                  )}
                >
                  {filter.label}
                  <span
                    className={cn(
                      'rounded-full px-1.5 py-0.5 text-[0.65rem] leading-none',
                      active ? 'bg-white/15 text-white' : 'bg-white/[0.06] text-copy-muted',
                    )}
                  >
                    {resourceCounts[filter.value]}
                  </span>
                </button>
              );
            })}
          </div>
        </div>

        {filteredBrowse.length === 0 ? (
          <EmptyState
            icon={Search}
            title="No add-ons match these filters"
            description="Try a different search term or clear the resource filter."
            action={
              <Button
                variant="secondary"
                onClick={() => {
                  setBrowseSearch('');
                  setResourceFilter('all');
                }}
              >
                Clear filters
              </Button>
            }
          />
        ) : (
          <RegistryAddonGrid items={filteredBrowse} />
        )}
      </div>
    );
  };

  return (
    <div className="container-page pb-20 pt-28 sm:pt-32">
      <div className="space-y-7">
        <header className="flex flex-col gap-6 lg:flex-row lg:items-end lg:justify-between">
          <div className="max-w-3xl">
            <p className="eyebrow">Extend LAFLIX</p>
            <h1 className="mt-2 font-display text-[2.2rem] font-extrabold leading-[1.02] tracking-[-0.03em] text-white sm:text-[2.7rem]">
              Add-ons
            </h1>
            <p className="mt-3 max-w-2xl text-[0.95rem] leading-relaxed text-copy-secondary">
              Install Stremio-compatible add-ons for catalogs, metadata, streams and subtitles.
              LAFLIX never executes add-on code — it only reads JSON over HTTP.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {tab === 'installed' ? (
              <Button
                variant="secondary"
                icon={<Activity className="h-4 w-4" aria-hidden="true" />}
                loading={healthAll.isPending}
                disabled={installedQuery.isLoading || installed.length === 0}
                onClick={() => healthAll.mutate()}
              >
                Check all health
              </Button>
            ) : (
              <Button
                variant="secondary"
                icon={
                  <RefreshCw
                    className={cn('h-4 w-4', (registryQuery.isFetching || refreshingRegistry) && 'animate-spin')}
                    aria-hidden="true"
                  />
                }
                disabled={registryQuery.isFetching || refreshingRegistry}
                onClick={() => void refreshRegistry()}
              >
                {registryQuery.isFetching || refreshingRegistry ? 'Refreshing registry…' : 'Refresh registry'}
              </Button>
            )}
          </div>
        </header>

        <Tabs items={tabItems} value={tab} onChange={setTab} variant="underline" />

        {tab !== 'installed' ? <InstallUrlBar /> : null}

        {tab === 'installed' ? renderInstalledBody() : renderRegistryBody()}

        <footer className="rounded-xl border border-white/[0.06] bg-white/[0.02] px-5 py-4">
          <div className="flex items-start gap-3">
            <ShieldCheck className="mt-0.5 h-4 w-4 shrink-0 text-copy-muted" aria-hidden="true" />
            <p className="text-xs leading-relaxed text-copy-muted">
              <span className="font-semibold text-copy-secondary">How add-ons work —</span> manifests
              are fetched over HTTPS with strict timeouts and response size limits; every network
              target is validated against private-network rules unless you allow local-network
              add-ons in Settings → Add-ons. Add-on responses are treated as untrusted data.
            </p>
          </div>
        </footer>
      </div>

      {configureAddon ? (
        <ConfigureAddonModal
          key={configureAddon.id}
          addon={configureAddon}
          open
          onClose={() => setConfigureId(null)}
        />
      ) : null}
    </div>
  );
}
