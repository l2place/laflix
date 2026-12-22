import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Pencil, Plus, Server, Trash2 } from 'lucide-react';
import { api, errorMessage } from '@/lib/api';
import { pluralize } from '@/lib/utils';
import type { ProviderRecord, ProviderUpsert } from '@/types/api';
import { toast } from '@/stores/uiStore';
import { Badge } from '@/components/ui/Badge';
import { Button } from '@/components/ui/Button';
import { Modal } from '@/components/ui/Modal';
import { Toggle } from '@/components/ui/Toggle';
import { EmptyState, ErrorState, Skeleton } from '@/components/ui/States';
import { SettingsGroup } from './parts';
import { ProviderEditorModal } from './ProviderEditorModal';
import { asRecord, asString, asStringArray } from './providerConfig';

function kindLabel(kind: ProviderRecord['kind']): string {
  return kind === 'directUrl' ? 'Direct URL template' : 'Local library';
}

function summarizeProvider(provider: ProviderRecord): { primary: string; secondary: string | null } {
  const config = asRecord(provider.config);
  if (provider.kind === 'localLibrary') {
    const roots = asStringArray(config.roots);
    const recursive = typeof config.recursive === 'boolean' ? config.recursive : true;
    return {
      primary: roots.length > 0 ? roots.join(' · ') : 'No folders configured',
      secondary: `${pluralize(roots.length, 'folder')} · ${recursive ? 'includes subfolders' : 'top level only'}`,
    };
  }
  const template = asString(config.urlTemplate);
  const entryCount = Array.isArray(config.entries) ? config.entries.length : 0;
  const mode = asString(config.mode) || 'auto';
  const quality = asString(config.quality);
  const secondary = [
    `mode ${mode}`,
    quality ? `quality ${quality}` : null,
    pluralize(entryCount, 'entry', 'entries'),
  ]
    .filter(Boolean)
    .join(' · ');
  return {
    primary: template || (entryCount > 0 ? 'Per-title entries only' : 'No URL template'),
    secondary,
  };
}

function ProvidersSkeleton() {
  return (
    <div className="space-y-2.5" aria-busy="true" aria-label="Loading providers">
      {[0, 1, 2].map((row) => (
        <div key={row} className="rounded-xl border border-white/[0.06] bg-white/[0.02] p-4">
          <div className="flex items-start justify-between gap-4">
            <div className="min-w-0 flex-1 space-y-2.5">
              <Skeleton className="h-4 w-40" />
              <Skeleton className="h-3 w-64 max-w-full" />
              <Skeleton className="h-3 w-32" />
            </div>
            <Skeleton className="h-6 w-11 shrink-0 rounded-full" />
          </div>
        </div>
      ))}
    </div>
  );
}

export function ProvidersPanel() {
  const queryClient = useQueryClient();
  const [editor, setEditor] = useState<{ key: string; provider: ProviderRecord | null } | null>(null);
  const [deleting, setDeleting] = useState<ProviderRecord | null>(null);

  const providersQuery = useQuery({
    queryKey: ['providers'],
    queryFn: api.providers.list,
    staleTime: 30_000,
  });

  const toggleMutation = useMutation({
    mutationFn: ({ provider, enabled }: { provider: ProviderRecord; enabled: boolean }) =>
      api.providers.update(provider.id, {
        kind: provider.kind,
        name: provider.name,
        config: provider.config,
        enabled,
        priority: provider.priority,
      }),
    onSuccess: (_saved, { provider, enabled }) => {
      void queryClient.invalidateQueries({ queryKey: ['providers'] });
      toast(`${provider.name} ${enabled ? 'enabled' : 'disabled'}`, 'success');
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const saveMutation = useMutation({
    mutationFn: ({ id, body }: { id: string | null; body: ProviderUpsert }) =>
      id ? api.providers.update(id, body) : api.providers.create(body),
    onSuccess: (saved, { id }) => {
      void queryClient.invalidateQueries({ queryKey: ['providers'] });
      toast(id ? `Updated ${saved.name}` : `Added ${saved.name}`, 'success');
      setEditor(null);
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => api.providers.remove(id),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['providers'] });
      toast('Provider deleted', 'success');
      setDeleting(null);
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const providers = providersQuery.data ?? [];

  return (
    <SettingsGroup
      title="Stream providers"
      description="Sources that resolve stream URLs or local files outside of add-ons. Provider changes are saved immediately."
      contentClassName="pt-4"
    >
      {providersQuery.isLoading ? (
        <ProvidersSkeleton />
      ) : providersQuery.isError || !providersQuery.data ? (
        <ErrorState
          title="Couldn't load providers"
          message={errorMessage(providersQuery.error)}
          onRetry={() => void providersQuery.refetch()}
        />
      ) : providers.length === 0 ? (
        <EmptyState
          icon={Server}
          title="No custom providers yet"
          description="Providers add stream sources beyond add-ons — a direct URL template for your own HTTP, HLS or DASH host, or folders of local media files. Nothing is preconfigured; you supply every URL and path."
          action={
            <Button
              variant="primary"
              icon={<Plus className="h-4 w-4" aria-hidden />}
              onClick={() => setEditor({ key: 'new', provider: null })}
            >
              Add provider
            </Button>
          }
        />
      ) : (
        <>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="text-xs text-copy-muted">{pluralize(providers.length, 'provider')}</p>
            <Button
              variant="primary"
              size="sm"
              icon={<Plus className="h-3.5 w-3.5" aria-hidden />}
              onClick={() => setEditor({ key: 'new', provider: null })}
            >
              Add provider
            </Button>
          </div>

          <ul className="mt-3 space-y-2.5">
            {providers.map((provider) => {
              const summary = summarizeProvider(provider);
              const pendingToggle =
                toggleMutation.isPending && toggleMutation.variables?.provider.id === provider.id
                  ? toggleMutation.variables.enabled
                  : null;
              const enabled = pendingToggle ?? provider.enabled;
              return (
                <li key={provider.id} className="rounded-xl border border-white/[0.06] bg-white/[0.02] p-4">
                  <div className="flex flex-col gap-3 lg:flex-row lg:items-start lg:justify-between">
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <h4 className="truncate font-display text-[0.98rem] font-bold text-white">
                          {provider.name}
                        </h4>
                        <Badge tone="outline">{kindLabel(provider.kind)}</Badge>
                        <span className="rounded bg-white/[0.05] px-1.5 py-0.5 text-[0.65rem] font-semibold uppercase tracking-[0.06em] text-copy-muted">
                          Priority {provider.priority}
                        </span>
                      </div>
                      <p className="mt-1.5 break-all font-mono text-xs text-copy-secondary">{summary.primary}</p>
                      {summary.secondary ? (
                        <p className="mt-1 text-xs text-copy-muted">{summary.secondary}</p>
                      ) : null}
                    </div>

                    <div className="flex shrink-0 flex-wrap items-center gap-2">
                      <div className="flex items-center gap-2 rounded-lg border border-white/[0.07] bg-white/[0.02] px-2.5 py-1.5">
                        <span className="text-xs text-copy-secondary">{enabled ? 'Enabled' : 'Disabled'}</span>
                        <Toggle
                          checked={enabled}
                          onChange={(next) => toggleMutation.mutate({ provider, enabled: next })}
                          label={`${enabled ? 'Disable' : 'Enable'} ${provider.name}`}
                        />
                      </div>
                      <Button
                        variant="outline"
                        size="sm"
                        icon={<Pencil className="h-3.5 w-3.5" aria-hidden />}
                        onClick={() => setEditor({ key: provider.id, provider })}
                      >
                        Edit
                      </Button>
                      <Button
                        variant="danger"
                        size="sm"
                        icon={<Trash2 className="h-3.5 w-3.5" aria-hidden />}
                        onClick={() => setDeleting(provider)}
                      >
                        Delete
                      </Button>
                    </div>
                  </div>
                </li>
              );
            })}
          </ul>
        </>
      )}

      {editor ? (
        <ProviderEditorModal
          key={editor.key}
          provider={editor.provider}
          pending={saveMutation.isPending}
          onClose={() => {
            if (!saveMutation.isPending) setEditor(null);
          }}
          onSubmit={(body) => saveMutation.mutate({ id: editor.provider?.id ?? null, body })}
        />
      ) : null}

      <Modal
        open={deleting !== null}
        onClose={() => {
          if (!deleteMutation.isPending) setDeleting(null);
        }}
        title={deleting ? `Delete "${deleting.name}"?` : 'Delete provider'}
        description="Streams from this provider stop being offered immediately. This can't be undone."
        size="sm"
        footer={
          <>
            <Button variant="ghost" onClick={() => setDeleting(null)} disabled={deleteMutation.isPending}>
              Cancel
            </Button>
            <Button
              variant="danger"
              loading={deleteMutation.isPending}
              onClick={() => {
                if (deleting) deleteMutation.mutate(deleting.id);
              }}
            >
              Delete provider
            </Button>
          </>
        }
      >
        <p className="text-sm text-copy-secondary">
          {deleting ? kindLabel(deleting.kind) : ''}
        </p>
      </Modal>
    </SettingsGroup>
  );
}
