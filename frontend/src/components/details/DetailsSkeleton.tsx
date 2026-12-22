import { Skeleton } from '@/components/ui/States';

export function DetailsSkeleton() {
  return (
    <div aria-busy="true" aria-label="Loading title details" className="min-h-screen bg-ink pb-24">
      <div className="relative overflow-hidden">
        <div className="absolute inset-0 shimmer opacity-50" aria-hidden="true" />
        <div
          className="absolute inset-0 bg-gradient-to-t from-ink via-ink/60 to-ink/20"
          aria-hidden="true"
        />
        <div className="container-page relative flex min-h-[46vh] items-end pb-8 pt-28 sm:min-h-[56vh] sm:pb-10 sm:pt-32 lg:min-h-[62vh] lg:pb-12">
          <div className="flex w-full items-end gap-4 sm:gap-7">
            <Skeleton className="aspect-[2/3] w-24 shrink-0 rounded-lg sm:w-48 lg:w-56" />
            <div className="min-w-0 flex-1 space-y-3.5">
              <Skeleton className="h-3 w-24" />
              <Skeleton className="h-9 w-[min(420px,80%)] sm:h-12 lg:h-14" />
              <div className="flex flex-wrap gap-2">
                <Skeleton className="h-4 w-12" />
                <Skeleton className="h-4 w-16" />
                <Skeleton className="h-4 w-14" />
                <Skeleton className="h-4 w-20" />
              </div>
              <div className="flex flex-wrap gap-1.5">
                <Skeleton className="h-6 w-16 rounded-full" />
                <Skeleton className="h-6 w-20 rounded-full" />
                <Skeleton className="h-6 w-14 rounded-full" />
              </div>
              <div className="flex flex-wrap items-center gap-2.5 pt-1">
                <Skeleton className="h-12 w-28 rounded-md" />
                <Skeleton className="h-12 w-36 rounded-md" />
                <Skeleton className="h-12 w-12 rounded-full" />
                <Skeleton className="h-12 w-12 rounded-full" />
                <Skeleton className="h-12 w-12 rounded-full" />
              </div>
            </div>
          </div>
        </div>
      </div>

      <div className="container-page mt-4 space-y-10 sm:space-y-12">
        <div className="space-y-3">
          <Skeleton className="h-6 w-28" />
          <Skeleton className="h-4 w-full max-w-3xl" />
          <Skeleton className="h-4 w-full max-w-2xl" />
          <Skeleton className="h-4 w-2/3 max-w-xl" />
        </div>
        <div className="grid gap-8 lg:grid-cols-[minmax(0,1fr)_360px] lg:gap-12">
          <div className="space-y-4">
            <Skeleton className="h-6 w-24" />
            <div className="flex flex-wrap gap-2">
              {Array.from({ length: 6 }).map((_, index) => (
                <Skeleton key={index} className="h-8 w-24 rounded-full" />
              ))}
            </div>
          </div>
          <div className="space-y-3 rounded-xl border border-white/[0.06] bg-white/[0.02] p-5">
            <Skeleton className="h-5 w-24" />
            <Skeleton className="h-4 w-full" />
            <Skeleton className="h-4 w-full" />
            <Skeleton className="h-4 w-3/4" />
          </div>
        </div>
      </div>
    </div>
  );
}
