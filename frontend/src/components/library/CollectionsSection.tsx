import { useEffect, useState } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  ArrowLeft,
  FolderHeart,
  FolderOpen,
  FolderPlus,
  Pencil,
  Plus,
  Trash2,
} from 'lucide-react';
import { api, errorMessage } from '@/lib/api';
import { pluralize, relativeTime } from '@/lib/utils';
import type {
  Collection,
  CreateCollectionRequest,
  MediaSummary,
  UpdateCollectionRequest,
} from '@/types/api';
import { toast } from '@/stores/uiStore';
import { Artwork } from '@/components/media/Artwork';
import { Button } from '@/components/ui/Button';
import { Modal } from '@/components/ui/Modal';
import { EmptyState, ErrorState, InlineNotice, PosterGridSkeleton, Skeleton } from '@/components/ui/States';
import { useLibraryInvalidation } from './useLibraryInvalidation';
import { LibraryPosterGrid } from './LibraryPosterGrid';
import { CollectionFormModal } from './CollectionFormModal';

const CTA_LINK =
  'inline-flex h-10 items-center justify-center gap-2 rounded-md bg-brand px-4 text-sm font-semibold text-white shadow-[0_10px_30px_-12px_rgba(229,9,20,0.8)] transition-colors hover:bg-brand-hover';

function CollectionCard({ collection }: { collection: Collection }) {
  const preview = collection.items.slice(0, 3);
  const href = `/library?tab=collections&collection=${encodeURIComponent(collection.id)}`;
  return (
    <Link
      to={href}
      className="group flex flex-col overflow-hidden rounded-xl border border-white/[0.06] bg-ink-card/70 transition-all duration-300 ease-cinema hover:-translate-y-0.5 hover:border-white/[0.14] hover:bg-ink-card hover:shadow-lift"
    >
      {preview.length > 0 ? (
        <div className="flex aspect-[16/9] gap-px overflow-hidden bg-white/[0.08]" aria-hidden="true">
          {preview.map((item) => (
            <div key={`${item.type}:${item.id}`} className="relative min-w-0 flex-1 overflow-hidden">
              <Artwork
                src={item.poster ?? item.background}
                alt=""
                title={item.name}
                kind="poster"
                className="h-full w-full"
                imgClassName="group-hover:scale-[1.04]"
              />
            </div>
          ))}
        </div>
      ) : (
        <div
          className="relative flex aspect-[16/9] items-center justify-center overflow-hidden"
          style={{
            backgroundImage:
              'radial-gradient(circle at 30% 20%, rgba(229,9,20,0.18), transparent 55%), linear-gradient(135deg, #1b1b1e, #101011)',
          }}
          aria-hidden="true"
        >
          <FolderHeart className="h-9 w-9 text-white/30 transition-transform duration-300 group-hover:scale-105" />
        </div>
      )}
      <div className="flex flex-1 flex-col gap-1.5 p-4">
        <h3 className="line-clamp-1 font-display text-[1.05rem] font-bold text-white">{collection.name}</h3>
        <p className="text-[0.68rem] font-semibold uppercase tracking-[0.1em] text-copy-muted">
          {pluralize(collection.items.length, 'title')}
        </p>
        {collection.description ? (
          <p className="line-clamp-2 text-xs leading-relaxed text-copy-secondary">{collection.description}</p>
        ) : (
          <p className="line-clamp-2 text-xs italic leading-relaxed text-copy-muted">No description</p>
        )}
        <p className="mt-auto pt-2 text-[0.7rem] text-copy-muted">Updated {relativeTime(collection.updatedAt)}</p>
      </div>
    </Link>
  );
}

function CollectionsIndexSkeleton() {
  return (
    <div aria-busy="true" aria-label="Loading collections">
      <div className="flex items-center justify-between gap-3">
        <Skeleton className="h-4 w-32" />
        <Skeleton className="h-10 w-36 rounded-md" />
      </div>
      <div
        className="mt-4 grid gap-4"
        style={{ gridTemplateColumns: 'repeat(auto-fill, minmax(min(100%, 280px), 1fr))' }}
      >
        {Array.from({ length: 6 }).map((_, index) => (
          <div key={index} className="overflow-hidden rounded-xl border border-white/[0.06] bg-ink-card/70">
            <Skeleton className="aspect-[16/9] w-full rounded-none" />
            <div className="space-y-2.5 p-4">
              <Skeleton className="h-4 w-2/3" />
              <Skeleton className="h-3 w-20" />
              <Skeleton className="h-3 w-full" />
              <Skeleton className="h-3 w-4/5" />
              <Skeleton className="h-3 w-24" />
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

function CollectionDetailSkeleton() {
  return (
    <div aria-busy="true" aria-label="Loading collection">
      <Skeleton className="h-4 w-28" />
      <div className="mt-5 space-y-3">
        <Skeleton className="h-3 w-20" />
        <Skeleton className="h-9 w-72 max-w-full" />
        <Skeleton className="h-4 w-96 max-w-full" />
        <Skeleton className="h-3 w-40" />
      </div>
      <div className="mt-8">
        <PosterGridSkeleton count={6} />
      </div>
    </div>
  );
}

export function CollectionsSection({ collectionId }: { collectionId: string | null }) {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const invalidate = useLibraryInvalidation();

  const [createOpen, setCreateOpen] = useState(false);
  const [editOpen, setEditOpen] = useState(false);
  const [deleteOpen, setDeleteOpen] = useState(false);

  const collectionsQuery = useQuery({
    queryKey: ['collections'],
    queryFn: api.library.collections.list,
    staleTime: 30_000,
  });

  useEffect(() => {
    setEditOpen(false);
    setDeleteOpen(false);
  }, [collectionId]);

  const createMutation = useMutation({
    mutationFn: (body: CreateCollectionRequest) => api.library.collections.create(body),
    onSuccess: (created) => {
      queryClient.setQueryData<Collection[]>(['collections'], (prev) => (prev ? [...prev, created] : [created]));
      invalidate();
      toast(`Collection "${created.name}" created`, 'success');
      setCreateOpen(false);
      navigate(`/library?tab=collections&collection=${encodeURIComponent(created.id)}`);
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const updateMutation = useMutation({
    mutationFn: ({ id, body }: { id: string; body: UpdateCollectionRequest }) =>
      api.library.collections.update(id, body),
    onSuccess: (updated) => {
      queryClient.setQueryData<Collection[]>(['collections'], (prev) =>
        prev ? prev.map((item) => (item.id === updated.id ? updated : item)) : [updated],
      );
      invalidate();
      toast('Collection updated', 'success');
      setEditOpen(false);
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => api.library.collections.remove(id),
    onSuccess: (_result, id) => {
      queryClient.setQueryData<Collection[]>(['collections'], (prev) =>
        prev ? prev.filter((item) => item.id !== id) : [],
      );
      invalidate();
      toast('Collection deleted', 'success');
      setDeleteOpen(false);
      navigate('/library?tab=collections');
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const removeItem = useMutation({
    mutationFn: ({ targetId, item }: { targetId: string; item: MediaSummary }) =>
      api.library.collections.removeItem(targetId, item.type, item.id),
    onSuccess: (updated, { item }) => {
      queryClient.setQueryData<Collection[]>(['collections'], (prev) =>
        prev ? prev.map((entry) => (entry.id === updated.id ? updated : entry)) : [updated],
      );
      invalidate();
      toast(`Removed "${item.name}" from ${updated.name}`, 'success');
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const collections = collectionsQuery.data ?? [];
  const collection = collectionId ? collections.find((item) => item.id === collectionId) : undefined;

  const createModal = (
    <CollectionFormModal
      open={createOpen}
      onClose={() => {
        if (!createMutation.isPending) setCreateOpen(false);
      }}
      title="New collection"
      description="Group titles into your own shelf. You can add titles from any detail page."
      submitLabel="Create collection"
      pending={createMutation.isPending}
      onSubmit={(values) => createMutation.mutate(values)}
    />
  );

  if (collectionsQuery.isLoading) {
    return collectionId ? <CollectionDetailSkeleton /> : <CollectionsIndexSkeleton />;
  }

  if (collectionsQuery.isError || !collectionsQuery.data) {
    return (
      <ErrorState
        title="Couldn't load collections"
        message={errorMessage(collectionsQuery.error)}
        onRetry={() => void collectionsQuery.refetch()}
      />
    );
  }

  if (collection) {
    return (
      <>
        <div>
          <Link
            to="/library?tab=collections"
            className="inline-flex items-center gap-1.5 rounded text-sm font-medium text-copy-secondary transition-colors hover:text-white"
          >
            <ArrowLeft className="h-4 w-4" aria-hidden />
            All collections
          </Link>

          <div className="mt-4 flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between">
            <div className="min-w-0">
              <p className="eyebrow">Collection</p>
              <h2 className="mt-1.5 font-display text-3xl font-extrabold tracking-[-0.025em] text-white sm:text-4xl">
                {collection.name}
              </h2>
              {collection.description ? (
                <p className="mt-2 max-w-2xl whitespace-pre-line text-sm leading-relaxed text-copy-secondary">
                  {collection.description}
                </p>
              ) : null}
              <p className="mt-3 text-xs text-copy-muted">
                {pluralize(collection.items.length, 'title')} · Updated {relativeTime(collection.updatedAt)}
              </p>
            </div>
            <div className="flex shrink-0 items-center gap-2">
              <Button
                variant="outline"
                size="sm"
                icon={<Pencil className="h-3.5 w-3.5" aria-hidden />}
                onClick={() => setEditOpen(true)}
              >
                Edit
              </Button>
              <Button
                variant="danger"
                size="sm"
                icon={<Trash2 className="h-3.5 w-3.5" aria-hidden />}
                onClick={() => setDeleteOpen(true)}
              >
                Delete
              </Button>
            </div>
          </div>
        </div>

        <div className="mt-7">
          {collection.items.length === 0 ? (
            <EmptyState
              icon={FolderOpen}
              title="Nothing here yet — add titles from any detail page"
              description="Open any movie or series and use its Add to collection action to place it on this shelf."
              action={
                <Link to="/discover" className={CTA_LINK}>
                  Browse Discover
                </Link>
              }
            />
          ) : (
            <LibraryPosterGrid
              items={collection.items}
              onRemove={(item) => removeItem.mutate({ targetId: collection.id, item })}
              removeLabel={(item) => `Remove ${item.name} from ${collection.name}`}
            />
          )}
        </div>

        <CollectionFormModal
          open={editOpen}
          onClose={() => {
            if (!updateMutation.isPending) setEditOpen(false);
          }}
          title="Edit collection"
          submitLabel="Save changes"
          initialName={collection.name}
          initialDescription={collection.description ?? ''}
          pending={updateMutation.isPending}
          onSubmit={(values) => {
            updateMutation.mutate({
              id: collection.id,
              body: { name: values.name, description: values.description },
            });
          }}
        />

        <Modal
          open={deleteOpen}
          onClose={() => {
            if (!deleteMutation.isPending) setDeleteOpen(false);
          }}
          title={`Delete "${collection.name}"?`}
          description="The collection is removed from this device. Titles stay in your library and in any other collections."
          size="sm"
          footer={
            <>
              <Button variant="ghost" onClick={() => setDeleteOpen(false)} disabled={deleteMutation.isPending}>
                Cancel
              </Button>
              <Button
                variant="danger"
                loading={deleteMutation.isPending}
                onClick={() => deleteMutation.mutate(collection.id)}
              >
                Delete collection
              </Button>
            </>
          }
        >
          <p className="text-sm text-copy-secondary">This can&apos;t be undone.</p>
        </Modal>
      </>
    );
  }

  const showMissingNotice = Boolean(collectionId) && !collection;

  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p className="text-sm text-copy-secondary">
          {collections.length > 0 ? pluralize(collections.length, 'collection') : 'Group titles into your own shelves.'}
        </p>
        <Button
          variant="primary"
          icon={<Plus className="h-4 w-4" aria-hidden />}
          onClick={() => setCreateOpen(true)}
        >
          New collection
        </Button>
      </div>

      {showMissingNotice ? (
        <InlineNotice className="mt-4">That collection no longer exists. Showing all collections.</InlineNotice>
      ) : null}

      {collections.length === 0 ? (
        <EmptyState
          className="mt-4"
          icon={FolderPlus}
          title="No collections yet"
          description="Group titles into your own shelves — a director's run, a weekend marathon, or anything you want to come back to. Add titles from any detail page."
          action={
            <Button
              variant="primary"
              icon={<Plus className="h-4 w-4" aria-hidden />}
              onClick={() => setCreateOpen(true)}
            >
              New collection
            </Button>
          }
        />
      ) : (
        <div
          className="mt-4 grid gap-4"
          style={{ gridTemplateColumns: 'repeat(auto-fill, minmax(min(100%, 280px), 1fr))' }}
        >
          {collections.map((item) => (
            <CollectionCard key={item.id} collection={item} />
          ))}
        </div>
      )}

      {createModal}
    </>
  );
}
