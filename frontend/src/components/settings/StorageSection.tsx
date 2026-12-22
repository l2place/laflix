import { useRef, useState, type ChangeEvent } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Eraser, FileDown, FileUp, RefreshCw } from 'lucide-react';
import { api, errorMessage } from '@/lib/api';
import { formatBytes, pluralize } from '@/lib/utils';
import type { BackupPayload, Settings } from '@/types/api';
import { toast } from '@/stores/uiStore';
import { Button } from '@/components/ui/Button';
import { Modal } from '@/components/ui/Modal';
import { ErrorState, InlineNotice, Skeleton } from '@/components/ui/States';
import { SectionHeading, SettingsGroup } from './parts';

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function parseBackup(text: string): { ok: true; payload: BackupPayload } | { ok: false; error: string } {
  let raw: unknown;
  try {
    raw = JSON.parse(text) as unknown;
  } catch {
    return { ok: false, error: 'That file is not valid JSON.' };
  }
  if (!isRecord(raw)) return { ok: false, error: 'That file does not contain a LAFLIX backup object.' };

  const version = raw.version;
  if (typeof version !== 'number' || !Number.isFinite(version)) {
    return { ok: false, error: 'Backup is missing a numeric "version".' };
  }
  const exportedAt = raw.exportedAt;
  if (typeof exportedAt !== 'string' || Number.isNaN(Date.parse(exportedAt))) {
    return { ok: false, error: 'Backup is missing a valid "exportedAt" timestamp.' };
  }
  const watchlist = raw.watchlist;
  if (!Array.isArray(watchlist)) return { ok: false, error: 'Backup is missing the "watchlist" list.' };
  const favorites = raw.favorites;
  if (!Array.isArray(favorites)) return { ok: false, error: 'Backup is missing the "favorites" list.' };
  const progress = raw.progress;
  if (!Array.isArray(progress)) return { ok: false, error: 'Backup is missing the "progress" list.' };
  const collections = raw.collections;
  if (!Array.isArray(collections)) return { ok: false, error: 'Backup is missing the "collections" list.' };

  const settingsRaw = raw.settings;
  if (settingsRaw !== undefined && settingsRaw !== null && !isRecord(settingsRaw)) {
    return { ok: false, error: 'Backup "settings" must be an object or null.' };
  }

  // Version 2 fields are optional so older files still import cleanly.
  const optionalArray = (key: string): unknown[] | { error: string } => {
    const value = raw[key];
    if (value === undefined || value === null) return [];
    if (!Array.isArray(value)) return { error: `Backup "${key}" must be a list.` };
    return value;
  };
  const watchHistory = optionalArray('watchHistory');
  if (!Array.isArray(watchHistory)) return { ok: false, error: watchHistory.error };
  const searchHistory = optionalArray('searchHistory');
  if (!Array.isArray(searchHistory)) return { ok: false, error: searchHistory.error };
  const addons = optionalArray('addons');
  if (!Array.isArray(addons)) return { ok: false, error: addons.error };
  const providers = optionalArray('providers');
  if (!Array.isArray(providers)) return { ok: false, error: providers.error };

  return {
    ok: true,
    payload: {
      version,
      exportedAt,
      watchlist: watchlist as BackupPayload['watchlist'],
      favorites: favorites as BackupPayload['favorites'],
      progress: progress as BackupPayload['progress'],
      collections: collections as BackupPayload['collections'],
      watchHistory: watchHistory as BackupPayload['watchHistory'],
      searchHistory: searchHistory as BackupPayload['searchHistory'],
      addons: addons as BackupPayload['addons'],
      providers: providers as BackupPayload['providers'],
      settings: isRecord(settingsRaw) ? (settingsRaw as unknown as Settings) : null,
    },
  };
}

function StorageUsageSkeleton() {
  return (
    <div
      className="rounded-xl border border-white/[0.06] bg-ink-card/70 p-5 sm:p-6"
      aria-busy="true"
      aria-label="Loading storage usage"
    >
      <Skeleton className="h-4 w-40" />
      <Skeleton className="mt-2 h-3 w-72 max-w-full" />
      <div className="mt-5 grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
        {Array.from({ length: 6 }).map((_, index) => (
          <div key={index} className="rounded-lg border border-white/[0.06] bg-white/[0.02] p-3.5">
            <Skeleton className="h-3 w-20" />
            <Skeleton className="mt-2.5 h-6 w-16" />
            <Skeleton className="mt-2 h-3 w-28" />
          </div>
        ))}
      </div>
    </div>
  );
}

export function StorageSection() {
  const queryClient = useQueryClient();
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [importError, setImportError] = useState<string | null>(null);
  const [pendingImport, setPendingImport] = useState<BackupPayload | null>(null);

  const storageQuery = useQuery({
    queryKey: ['storage'],
    queryFn: api.storage.report,
    staleTime: 15_000,
  });

  const clearCache = useMutation({
    mutationFn: () => api.storage.clearCache(),
    onSuccess: (result) => {
      void queryClient.invalidateQueries({ queryKey: ['storage'] });
      toast(`Cleared ${pluralize(result.clearedEntries, 'cached entry', 'cached entries')}`, 'success');
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const exportBackup = useMutation({
    mutationFn: () => api.storage.backup(),
    onSuccess: (payload) => {
      const blob = new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement('a');
      anchor.href = url;
      anchor.download = `laflix-backup-${new Date().toISOString().slice(0, 10)}.json`;
      document.body.appendChild(anchor);
      anchor.click();
      anchor.remove();
      window.setTimeout(() => URL.revokeObjectURL(url), 1000);
      toast(
        `Data file exported — ${pluralize(payload.watchlist.length, 'watchlist entry', 'watchlist entries')}, ${pluralize(payload.progress.length, 'progress entry', 'progress entries')}, ${pluralize(payload.watchHistory.length, 'history entry', 'history entries')}, ${pluralize(payload.addons.length, 'add-on', 'add-ons')}, ${pluralize(payload.providers.length, 'provider')}`,
        'success',
      );
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const importBackup = useMutation({
    mutationFn: (payload: BackupPayload) => api.storage.importBackup(payload),
    onSuccess: (summary) => {
      toast(
        `Data imported — ${pluralize(summary.watchlist, 'watchlist entry', 'watchlist entries')}, ${pluralize(summary.progress, 'progress entry', 'progress entries')}, ${pluralize(summary.watchHistory, 'history entry', 'history entries')}, ${pluralize(summary.addons, 'add-on', 'add-ons')}, ${pluralize(summary.providers, 'provider')}`,
        'success',
      );
      setPendingImport(null);
      setImportError(null);
      void queryClient.invalidateQueries();
      if (summary.settingsApplied) {
        void queryClient.invalidateQueries({ queryKey: ['settings'] });
      }
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const handleFileChange = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file) return;
    setImportError(null);
    try {
      const text = await file.text();
      const result = parseBackup(text);
      if (!result.ok) {
        setImportError(result.error);
        return;
      }
      setPendingImport(result.payload);
    } catch (err) {
      setImportError(errorMessage(err));
    }
  };

  const report = storageQuery.data;
  const summaryRows = pendingImport
    ? [
        { label: 'Watchlist', count: pendingImport.watchlist.length },
        { label: 'Favorites', count: pendingImport.favorites.length },
        { label: 'Progress entries', count: pendingImport.progress.length },
        { label: 'Continue watching', count: pendingImport.progress.filter((p) => !p.completed).length },
        { label: 'History entries', count: pendingImport.watchHistory.length },
        { label: 'Collections', count: pendingImport.collections.length },
        { label: 'Add-ons', count: pendingImport.addons.length },
        { label: 'Providers', count: pendingImport.providers.length },
      ]
    : [];

  return (
    <div className="space-y-5">
      <SectionHeading
        title="Storage"
        description="Local database, caches, backups and data cleanup."
      />

      {storageQuery.isLoading ? (
        <StorageUsageSkeleton />
      ) : storageQuery.isError || !report ? (
        <ErrorState
          title="Couldn't read storage usage"
          message={errorMessage(storageQuery.error)}
          onRetry={() => void storageQuery.refetch()}
        />
      ) : (
        <SettingsGroup
          title="Local storage"
          description="Everything is stored under your local LAFLIX data and cache directories."
          contentClassName="pt-4"
        >
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {[
              { label: 'Database', value: formatBytes(report.databaseBytes), hint: 'SQLite library and settings' },
              { label: 'Cache directory', value: formatBytes(report.cacheBytes), hint: 'Temporary cached files' },
              { label: 'Downloads', value: formatBytes(report.downloadsBytes), hint: 'Torrent downloads folder' },
              { label: 'Subtitle cache', value: formatBytes(report.subtitleCacheBytes), hint: 'Converted subtitle tracks' },
              {
                label: 'Metadata cache',
                value: formatBytes(report.metadataCacheBytes),
                hint: pluralize(report.metadataCacheEntries, 'cached entry', 'cached entries'),
              },
            ].map((stat) => (
              <div key={stat.label} className="rounded-lg border border-white/[0.06] bg-white/[0.02] p-3.5">
                <p className="text-[0.66rem] font-semibold uppercase tracking-[0.14em] text-copy-muted">
                  {stat.label}
                </p>
                <p className="mt-1.5 font-display text-xl font-extrabold leading-none text-white">
                  {stat.value}
                </p>
                <p className="mt-1.5 text-xs text-copy-muted">{stat.hint}</p>
              </div>
            ))}
          </div>

          <div className="mt-5 space-y-2.5 border-t border-white/[0.06] pt-4">
            {[
              { label: 'Data directory', value: report.dataDir },
              { label: 'Cache directory', value: report.cacheDir },
              { label: 'Downloads', value: report.downloadDir },
            ].map((row) => (
              <div key={row.label} className="flex flex-col gap-1 sm:flex-row sm:items-baseline sm:gap-3">
                <span className="w-32 shrink-0 text-xs text-copy-muted">{row.label}</span>
                <span
                  className="block min-w-0 truncate font-mono text-xs text-copy-secondary sm:flex-1"
                  title={row.value}
                >
                  {row.value}
                </span>
              </div>
            ))}
          </div>

          <div className="mt-5 flex flex-wrap gap-2 border-t border-white/[0.06] pt-4">
            <Button
              variant="outline"
              size="sm"
              icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden />}
              loading={storageQuery.isFetching}
              onClick={() => void storageQuery.refetch()}
            >
              Refresh
            </Button>
            <Button
              variant="danger"
              size="sm"
              icon={<Eraser className="h-3.5 w-3.5" aria-hidden />}
              loading={clearCache.isPending}
              onClick={() => clearCache.mutate()}
            >
              Clear metadata cache
            </Button>
          </div>
        </SettingsGroup>
      )}

      <SettingsGroup
        title="Data & sync"
        description="No account, no cloud. One JSON file carries your whole LAFLIX setup to another device."
        contentClassName="space-y-4 pt-4"
      >
        {importError ? (
          <InlineNotice tone="error" className="items-start">
            <span className="min-w-0">{importError}</span>
          </InlineNotice>
        ) : null}
        <div className="flex flex-wrap gap-2">
          <Button
            variant="secondary"
            icon={<FileDown className="h-4 w-4" aria-hidden />}
            loading={exportBackup.isPending}
            onClick={() => exportBackup.mutate()}
          >
            Export data file
          </Button>
          <Button
            variant="outline"
            icon={<FileUp className="h-4 w-4" aria-hidden />}
            onClick={() => fileInputRef.current?.click()}
          >
            Import data file
          </Button>
          <input
            ref={fileInputRef}
            type="file"
            accept="application/json,.json"
            className="hidden"
            onChange={(event) => void handleFileChange(event)}
          />
        </div>
        <div className="rounded-lg border border-white/[0.06] bg-white/[0.02] p-3.5 text-xs leading-relaxed text-copy-secondary">
          <p className="font-medium text-white">Sync between devices</p>
          <ol className="mt-1.5 list-decimal space-y-1 pl-4 text-copy-muted">
            <li>Export on the device where you stopped watching, and save the JSON file anywhere (cloud drive, USB, chat to yourself).</li>
            <li>On the other device open Settings → Storage → Import data file and pick the same file.</li>
            <li>Import merges by keeping existing data and updating matching entries — import the newest file whenever you switch.</li>
          </ol>
          <p className="mt-2 text-copy-muted">
            Included: watch progress (resume points), watch history, watchlist, favorites, collections, search
            history, settings, installed add-ons and providers.
          </p>
        </div>
        <p className="text-xs leading-relaxed text-warning/90">
          The file is not encrypted. It contains your add-on configuration and provider URLs/headers (including
          any API keys or tokens you entered), so keep it private. Nothing is uploaded anywhere — LAFLIX has no
          accounts and never sends this data to a server.
        </p>
      </SettingsGroup>

      <Modal
        open={pendingImport !== null}
        onClose={() => {
          if (!importBackup.isPending) setPendingImport(null);
        }}
        title="Import this data file?"
        description="Existing data is kept; matching entries are updated."
        size="sm"
        footer={
          <>
            <Button
              variant="ghost"
              onClick={() => setPendingImport(null)}
              disabled={importBackup.isPending}
            >
              Cancel
            </Button>
            <Button
              variant="primary"
              loading={importBackup.isPending}
              onClick={() => {
                if (pendingImport) importBackup.mutate(pendingImport);
              }}
            >
              Import data
            </Button>
          </>
        }
      >
        {pendingImport ? (
          <div className="space-y-3">
            <dl className="grid grid-cols-2 gap-2">
              {summaryRows.map((row) => (
                <div
                  key={row.label}
                  className="rounded-lg border border-white/[0.07] bg-white/[0.02] px-3 py-2"
                >
                  <dt className="text-[0.68rem] uppercase tracking-[0.1em] text-copy-muted">{row.label}</dt>
                  <dd className="mt-0.5 font-display text-lg font-extrabold tabular-nums text-white">
                    {row.count}
                  </dd>
                </div>
              ))}
            </dl>
            <p className="text-xs leading-relaxed text-copy-secondary">
              Exported {new Date(pendingImport.exportedAt).toLocaleString()} · format v
              {pendingImport.version}
              {pendingImport.settings ? ' · includes settings' : ''}
            </p>
            <p className="text-xs leading-relaxed text-copy-muted">
              Existing data is kept; matching entries, add-ons and providers are updated. Watch history stays
              de-duplicated if you import the same file twice.
            </p>
          </div>
        ) : null}
      </Modal>
    </div>
  );
}
