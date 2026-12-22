import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { History, Search, Trash2 } from 'lucide-react';
import { api, errorMessage } from '@/lib/api';
import { pluralize } from '@/lib/utils';
import type { Settings } from '@/types/api';
import { toast } from '@/stores/uiStore';
import { Button } from '@/components/ui/Button';
import { TextInput, SettingRow } from '@/components/ui/Field';
import { Modal } from '@/components/ui/Modal';
import { Toggle } from '@/components/ui/Toggle';
import { InlineNotice, Skeleton } from '@/components/ui/States';
import { SectionHeading, SettingsGroup } from './parts';

export function PrivacySection({
  value,
  onChange,
}: {
  value: Settings['privacy'];
  onChange: (next: Settings['privacy']) => void;
}) {
  const queryClient = useQueryClient();
  const navigate = useNavigate();

  const [clearActivityOpen, setClearActivityOpen] = useState(false);
  const [resetOpen, setResetOpen] = useState(false);
  const [keepAddons, setKeepAddons] = useState(true);
  const [keepProviders, setKeepProviders] = useState(true);
  const [confirmText, setConfirmText] = useState('');

  const historyCountQuery = useQuery({
    queryKey: ['history', 1000],
    queryFn: () => api.library.history(1000),
    staleTime: 30_000,
  });
  const searchHistoryQuery = useQuery({
    queryKey: ['search-history'],
    queryFn: api.search.history,
    staleTime: 30_000,
  });

  const clearActivity = useMutation({
    mutationFn: () => api.storage.clearActivity(),
    onSuccess: () => {
      for (const key of ['history', 'library', 'home', 'progress']) {
        void queryClient.invalidateQueries({ queryKey: [key] });
      }
      toast('Watch history and viewing progress cleared', 'success');
      setClearActivityOpen(false);
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const clearSearchHistory = useMutation({
    mutationFn: () => api.search.clearHistory(),
    onSuccess: (result) => {
      void queryClient.invalidateQueries({ queryKey: ['search-history'] });
      toast(`Cleared ${pluralize(result.cleared, 'search', 'searches')}`, 'success');
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const resetMutation = useMutation({
    mutationFn: (body: { confirm: boolean; keepAddons: boolean; keepProviders: boolean }) =>
      api.storage.reset(body),
    onSuccess: async () => {
      queryClient.clear();
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ['settings'] }),
        queryClient.invalidateQueries({ queryKey: ['home'] }),
      ]);
      toast('Local data reset', 'success');
      setResetOpen(false);
      navigate('/');
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const openReset = () => {
    setKeepAddons(true);
    setKeepProviders(true);
    setConfirmText('');
    setResetOpen(true);
  };

  const historyCount = historyCountQuery.data?.length ?? 0;
  const searchCount = searchHistoryQuery.data?.length ?? 0;

  return (
    <div className="space-y-5">
      <SectionHeading
        title="Privacy"
        description="What stays in local history and how to wipe it. Nothing leaves this device."
      />

      <SettingsGroup title="History & privacy" contentClassName="divide-y divide-white/[0.06]">
        <SettingRow
          title="Save watch history"
          description="Record what you watch so you can resume and review history."
        >
          <Toggle
            checked={value.saveWatchHistory}
            onChange={(next) => onChange({ ...value, saveWatchHistory: next })}
            label="Save watch history"
          />
        </SettingRow>
        <SettingRow
          title="Save search history"
          description="Keep recent searches on this device for quick recall."
        >
          <Toggle
            checked={value.saveSearchHistory}
            onChange={(next) => onChange({ ...value, saveSearchHistory: next })}
            label="Save search history"
          />
        </SettingRow>
        <SettingRow
          title="Show recently watched on Home"
          description="Include a Recently Watched row on the Home page."
        >
          <Toggle
            checked={value.recentlyWatchedOnHome}
            onChange={(next) => onChange({ ...value, recentlyWatchedOnHome: next })}
            label="Show recently watched on Home"
          />
        </SettingRow>
        <SettingRow
          title="Analytics preference"
          description="LAFLIX has no telemetry endpoint; this preference is stored locally and sends nothing."
        >
          <Toggle
            checked={value.analyticsEnabled}
            onChange={(next) => onChange({ ...value, analyticsEnabled: next })}
            label="Analytics preference"
          />
        </SettingRow>
      </SettingsGroup>

      <SettingsGroup
        title="Watch history"
        description="Entries recorded when playback starts or progresses."
        contentClassName="pt-4"
      >
        <div className="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
          <div className="min-w-0">
            {historyCountQuery.isLoading ? (
              <div className="space-y-2" aria-busy="true" aria-label="Counting watch history entries">
                <Skeleton className="h-7 w-28" />
                <Skeleton className="h-3 w-48" />
              </div>
            ) : historyCountQuery.isError ? (
              <div className="space-y-1">
                <p className="text-sm font-medium text-white">Couldn&apos;t count watch history</p>
                <p className="text-xs leading-relaxed text-copy-secondary">
                  {errorMessage(historyCountQuery.error)}
                </p>
              </div>
            ) : (
              <>
                <p className="font-display text-2xl font-extrabold leading-none text-white">
                  {pluralize(historyCount, 'entry', 'entries')}
                </p>
                <p className="mt-1.5 text-xs leading-relaxed text-copy-secondary">
                  Clearing removes history entries plus resume points and completion states.
                </p>
              </>
            )}
          </div>
          <div className="flex shrink-0 flex-wrap gap-2">
            {historyCountQuery.isError ? (
              <Button variant="ghost" size="sm" onClick={() => void historyCountQuery.refetch()}>
                Retry
              </Button>
            ) : null}
            <Button
              variant="danger"
              icon={<History className="h-4 w-4" aria-hidden />}
              disabled={
                historyCountQuery.isLoading || historyCountQuery.isError || historyCount === 0
              }
              onClick={() => setClearActivityOpen(true)}
              className="h-auto min-h-10 whitespace-normal py-2 text-left leading-snug"
            >
              Clear watch history &amp; viewing progress
            </Button>
          </div>
        </div>
      </SettingsGroup>

      <SettingsGroup
        title="Search history"
        description="Recent queries remembered for suggestions on this device."
        contentClassName="pt-4"
      >
        <div className="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
          <div className="min-w-0">
            {searchHistoryQuery.isLoading ? (
              <div className="space-y-2" aria-busy="true" aria-label="Counting search history entries">
                <Skeleton className="h-7 w-28" />
                <Skeleton className="h-3 w-40" />
              </div>
            ) : searchHistoryQuery.isError ? (
              <div className="space-y-1">
                <p className="text-sm font-medium text-white">Couldn&apos;t read search history</p>
                <p className="text-xs leading-relaxed text-copy-secondary">
                  {errorMessage(searchHistoryQuery.error)}
                </p>
              </div>
            ) : (
              <>
                <p className="font-display text-2xl font-extrabold leading-none text-white">
                  {pluralize(searchCount, 'recent search', 'recent searches')}
                </p>
                <p className="mt-1.5 text-xs leading-relaxed text-copy-secondary">
                  Clears saved queries only — your library and watch progress stay untouched.
                </p>
              </>
            )}
          </div>
          <div className="flex shrink-0 flex-wrap gap-2">
            {searchHistoryQuery.isError ? (
              <Button variant="ghost" size="sm" onClick={() => void searchHistoryQuery.refetch()}>
                Retry
              </Button>
            ) : null}
            <Button
              variant="outline"
              icon={<Search className="h-4 w-4" aria-hidden />}
              loading={clearSearchHistory.isPending}
              disabled={
                searchHistoryQuery.isLoading ||
                searchHistoryQuery.isError ||
                searchCount === 0 ||
                clearSearchHistory.isPending
              }
              onClick={() => clearSearchHistory.mutate()}
            >
              Clear search history
            </Button>
          </div>
        </div>
      </SettingsGroup>

      <SettingsGroup
        title="Danger zone"
        description="Reset LAFLIX to a clean local state. This cannot be undone."
        className="border-brand/25 bg-brand/[0.03]"
        contentClassName="pt-4"
      >
        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <p className="max-w-md text-sm leading-relaxed text-copy-secondary">
            Wipes your library, progress, history, collections and settings from this device. Installed
            add-ons and configured providers can be kept with the checkboxes in the reset dialog.
          </p>
          <Button
            variant="danger"
            icon={<Trash2 className="h-4 w-4" aria-hidden />}
            onClick={openReset}
            className="shrink-0"
          >
            Reset local data
          </Button>
        </div>
      </SettingsGroup>

      <Modal
        open={clearActivityOpen}
        onClose={() => {
          if (!clearActivity.isPending) setClearActivityOpen(false);
        }}
        title="Clear watch history & viewing progress?"
        description="This permanently deletes your watch history, resume points and completion states on this device. Your watchlist, favorites and collections are kept."
        size="sm"
        footer={
          <>
            <Button
              variant="ghost"
              onClick={() => setClearActivityOpen(false)}
              disabled={clearActivity.isPending}
            >
              Cancel
            </Button>
            <Button
              variant="danger"
              loading={clearActivity.isPending}
              onClick={() => clearActivity.mutate()}
            >
              Clear history &amp; progress
            </Button>
          </>
        }
      >
        <p className="text-sm text-copy-secondary">This can&apos;t be undone.</p>
      </Modal>

      <Modal
        open={resetOpen}
        onClose={() => {
          if (!resetMutation.isPending) setResetOpen(false);
        }}
        title="Reset local data?"
        size="md"
        footer={
          <>
            <Button
              variant="ghost"
              onClick={() => setResetOpen(false)}
              disabled={resetMutation.isPending}
            >
              Cancel
            </Button>
            <Button
              variant="primary"
              disabled={confirmText !== 'RESET'}
              loading={resetMutation.isPending}
              onClick={() => resetMutation.mutate({ confirm: true, keepAddons, keepProviders })}
            >
              Reset everything
            </Button>
          </>
        }
      >
        <div className="space-y-4">
          <InlineNotice tone="error">
            <span className="min-w-0">
              This permanently deletes your watchlist, favorites, playback progress, watch history, search
              history, collections and custom settings from this device. It cannot be undone.
            </span>
          </InlineNotice>

          <div className="space-y-2.5">
            <label className="flex cursor-pointer items-start gap-2.5 rounded-lg border border-white/[0.07] bg-white/[0.02] px-3 py-2.5">
              <input
                type="checkbox"
                checked={keepAddons}
                onChange={(event) => setKeepAddons(event.target.checked)}
                className="mt-0.5 h-4 w-4 accent-brand"
              />
              <span className="min-w-0">
                <span className="block text-sm font-medium text-white">Keep installed add-ons</span>
                <span className="mt-0.5 block text-xs text-copy-secondary">
                  Leaves installed add-ons and their configuration in place.
                </span>
              </span>
            </label>
            <label className="flex cursor-pointer items-start gap-2.5 rounded-lg border border-white/[0.07] bg-white/[0.02] px-3 py-2.5">
              <input
                type="checkbox"
                checked={keepProviders}
                onChange={(event) => setKeepProviders(event.target.checked)}
                className="mt-0.5 h-4 w-4 accent-brand"
              />
              <span className="min-w-0">
                <span className="block text-sm font-medium text-white">Keep configured providers</span>
                <span className="mt-0.5 block text-xs text-copy-secondary">
                  Leaves direct URL and local library providers in place.
                </span>
              </span>
            </label>
          </div>

          <TextInput
            label="Type RESET to confirm"
            value={confirmText}
            onChange={(event) => setConfirmText(event.target.value)}
            placeholder="RESET"
            autoComplete="off"
            spellCheck={false}
          />
        </div>
      </Modal>
    </div>
  );
}
