import { useEffect, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, FolderPlus, ListPlus, Loader2, Plus, RefreshCw } from 'lucide-react';
import type { CollectionItemRequest, MetaDetail } from '@/types/api';
import { api, errorMessage } from '@/lib/api';
import { cn, mediaYear } from '@/lib/utils';
import { Modal } from '@/components/ui/Modal';
import { Button } from '@/components/ui/Button';
import { TextInput } from '@/components/ui/Field';
import { EmptyState, ErrorState, InlineNotice, Skeleton } from '@/components/ui/States';
import { toast } from '@/stores/uiStore';

const COLLECTIONS_KEY = ['collections'] as const;

function itemRequestFor(media: MetaDetail): CollectionItemRequest {
  return {
    mediaId: media.id,
    type: media.type,
    name: media.name,
    poster: media.poster,
    year: mediaYear(media),
    addonId: media.addonId,
  };
}

function CollectionRowSkeleton() {
  return (
    <div className="flex items-center gap-3 rounded-lg border border-white/[0.06] bg-white/[0.02] px-3.5 py-3">
      <Skeleton className="h-9 w-9 shrink-0 rounded-md" />
      <div className="min-w-0 flex-1 space-y-1.5">
        <Skeleton className="h-3.5 w-1/2" />
        <Skeleton className="h-3 w-1/4" />
      </div>
      <Skeleton className="h-3.5 w-10" />
    </div>
  );
}

export function CollectionModal({
  open,
  onClose,
  media,
}: {
  open: boolean;
  onClose: () => void;
  media: MetaDetail;
}) {
  const queryClient = useQueryClient();
  const [newName, setNewName] = useState('');
  const [formError, setFormError] = useState<string | null>(null);

  const collectionsQuery = useQuery({
    queryKey: COLLECTIONS_KEY,
    queryFn: api.library.collections.list,
    enabled: open,
    staleTime: 0,
  });

  useEffect(() => {
    if (!open) {
      setNewName('');
      setFormError(null);
    }
  }, [open]);

  const invalidateCollections = () => {
    void queryClient.invalidateQueries({ queryKey: COLLECTIONS_KEY });
  };

  const addItem = useMutation({
    mutationFn: (collectionId: string) =>
      api.library.collections.addItem(collectionId, itemRequestFor(media)),
    onSuccess: (collection) => {
      invalidateCollections();
      toast(`Added to ${collection.name}`, 'success');
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const create = useMutation({
    mutationFn: async (name: string) => {
      const created = await api.library.collections.create({ name });
      try {
        return await api.library.collections.addItem(created.id, itemRequestFor(media));
      } catch (err) {
        throw new Error(
          `"${created.name}" was created, but this title could not be added: ${errorMessage(err)}`,
        );
      }
    },
    onSuccess: (collection) => {
      invalidateCollections();
      setNewName('');
      setFormError(null);
      toast(`Created "${collection.name}" and added ${media.name}`, 'success');
    },
    onError: (err) => {
      invalidateCollections();
      setFormError(errorMessage(err));
    },
  });

  const busy = addItem.isPending || create.isPending;

  const submitCreate = () => {
    if (busy) return;
    const name = newName.trim();
    if (!name) {
      setFormError('Give the collection a name first.');
      return;
    }
    if (name.length > 80) {
      setFormError('Keep the collection name under 80 characters.');
      return;
    }
    setFormError(null);
    create.mutate(name);
  };

  const collections = collectionsQuery.data ?? [];

  return (
    <Modal
      open={open}
      onClose={() => {
        if (!busy) onClose();
      }}
      title="Add to collection"
      description={media.name}
      size="md"
      bodyClassName="space-y-4"
    >
      {collectionsQuery.isPending ? (
        <div className="space-y-2" aria-busy="true" aria-label="Loading collections">
          {[0, 1, 2].map((index) => (
            <CollectionRowSkeleton key={index} />
          ))}
        </div>
      ) : collectionsQuery.isError ? (
        <ErrorState
          title="Couldn't load your collections"
          message={errorMessage(collectionsQuery.error)}
          onRetry={() => void collectionsQuery.refetch()}
        />
      ) : collections.length === 0 ? (
        <EmptyState
          icon={ListPlus}
          title="No collections yet"
          description="Create your first collection below — this title will be added to it right away."
          className="py-8"
        />
      ) : (
        <div className="space-y-2" role="list" aria-label="Your collections">
          {collections.map((collection) => {
            const already = collection.items.some(
              (item) => item.id === media.id && item.type === media.type,
            );
            const pending = addItem.isPending && addItem.variables === collection.id;
            return (
              <div role="listitem" key={collection.id}>
                <button
                  type="button"
                  data-focusable="true"
                  disabled={already || busy}
                  onClick={() => addItem.mutate(collection.id)}
                  className={cn(
                    'flex w-full items-center gap-3 rounded-lg border px-3.5 py-3 text-left transition-colors',
                    already
                      ? 'border-white/[0.06] bg-white/[0.02]'
                      : 'border-white/[0.08] bg-white/[0.03] hover:border-white/20 hover:bg-white/[0.07]',
                    'disabled:cursor-default',
                    busy && !pending && !already ? 'opacity-60' : '',
                  )}
                >
                  <span
                    className={cn(
                      'inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-md',
                      already ? 'bg-success/15 text-success' : 'bg-white/[0.06] text-copy-secondary',
                    )}
                  >
                    {pending ? (
                      <Loader2 className="h-4 w-4 animate-spin" aria-hidden />
                    ) : already ? (
                      <Check className="h-4 w-4" aria-hidden />
                    ) : (
                      <FolderPlus className="h-4 w-4" aria-hidden />
                    )}
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm font-semibold text-white">
                      {collection.name}
                    </span>
                    <span className="block truncate text-xs text-copy-muted">
                      {collection.items.length}{' '}
                      {collection.items.length === 1 ? 'title' : 'titles'}
                      {already ? ' · Already in this collection' : ''}
                    </span>
                  </span>
                  <span className="shrink-0 text-xs font-semibold text-copy-secondary">
                    {already ? 'Added' : pending ? 'Adding…' : 'Add'}
                  </span>
                </button>
              </div>
            );
          })}
        </div>
      )}

      <div className="border-t border-white/[0.07] pt-4">
        <form
          onSubmit={(event) => {
            event.preventDefault();
            submitCreate();
          }}
          className="space-y-2.5"
        >
          <TextInput
            label="New collection"
            placeholder="Collection name"
            value={newName}
            maxLength={80}
            disabled={create.isPending}
            onChange={(event) => {
              setNewName(event.target.value);
              if (formError) setFormError(null);
            }}
            error={formError}
            hint="The title is added to the new collection as soon as it is created."
          />
          <div className="flex items-center justify-end gap-2">
            {collectionsQuery.isError ? (
              <Button
                variant="ghost"
                size="sm"
                icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden />}
                onClick={() => void collectionsQuery.refetch()}
              >
                Reload collections
              </Button>
            ) : null}
            <Button
              type="submit"
              variant="primary"
              size="sm"
              loading={create.isPending}
              disabled={busy && !create.isPending}
              icon={<Plus className="h-4 w-4" aria-hidden />}
            >
              Create &amp; add
            </Button>
          </div>
        </form>
        {addItem.isError ? (
          <InlineNotice tone="error" className="mt-3">
            {errorMessage(addItem.error)}
          </InlineNotice>
        ) : null}
      </div>
    </Modal>
  );
}
