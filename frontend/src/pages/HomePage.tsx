import { Link } from 'react-router-dom';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ArrowRight, Puzzle, RefreshCw, ShieldCheck, Sparkles, Layers } from 'lucide-react';
import { api, errorMessage } from '@/lib/api';
import { Hero } from '@/components/media/Hero';
import { MediaRow } from '@/components/media/MediaRow';
import { ErrorState, InlineNotice, RowSkeleton, Skeleton } from '@/components/ui/States';
import { Button } from '@/components/ui/Button';
import { Logo } from '@/components/brand/Logo';
import { toast } from '@/stores/uiStore';
import type { CatalogSection, SectionLayout, SystemStatus } from '@/types/api';

const CINEMETA_MANIFEST = 'https://v3-cinemeta.strem.io/manifest.json';

function sectionHref(section: CatalogSection): string | null {
  if (section.catalog) {
    const params = new URLSearchParams({
      type: section.catalog.type,
      catalogId: section.catalog.id,
      addonId: section.catalog.addonId,
      title: section.title,
    });
    if (section.catalog.genre) params.set('genre', section.catalog.genre);
    return `/discover?${params.toString()}`;
  }
  switch (section.id) {
    case 'continue':
      return '/library?tab=watching';
    case 'watchlist':
      return '/library?tab=watchlist';
    case 'recent':
      return '/library?tab=recentlyWatched';
    default:
      return null;
  }
}

function HomeSkeleton() {
  return (
    <div aria-busy="true" aria-label="Loading homepage">
      <div className="relative flex min-h-[72vh] items-end overflow-hidden">
        <div className="absolute inset-0 shimmer opacity-60" aria-hidden="true" />
        <div className="absolute inset-0 bg-gradient-to-t from-ink via-ink/50 to-transparent" aria-hidden="true" />
        <div className="container-page relative space-y-4 pb-20 pt-40">
          <Skeleton className="h-3 w-32" />
          <Skeleton className="h-14 w-[min(560px,80vw)] sm:h-20" />
          <Skeleton className="h-4 w-56" />
          <Skeleton className="h-4 w-[min(480px,85vw)]" />
          <Skeleton className="h-4 w-[min(380px,70vw)]" />
          <div className="flex gap-3 pt-3">
            <Skeleton className="h-12 w-32 rounded-md" />
            <Skeleton className="h-12 w-36 rounded-md" />
            <Skeleton className="h-12 w-12 rounded-full" />
          </div>
        </div>
      </div>
      <div className="-mt-8 space-y-10 pb-16">
        <RowSkeleton layout="wide" />
        <RowSkeleton layout="poster" />
        <RowSkeleton layout="poster" />
      </div>
    </div>
  );
}

function Onboarding({ status }: { status: SystemStatus }) {
  const queryClient = useQueryClient();
  const install = useMutation({
    mutationFn: () => api.addons.install(CINEMETA_MANIFEST),
    onSuccess: (addon) => {
      toast(`Installed ${addon.name} v${addon.version}`, 'success');
      void queryClient.invalidateQueries({ queryKey: ['home'] });
      void queryClient.invalidateQueries({ queryKey: ['addons'] });
      void queryClient.invalidateQueries({ queryKey: ['catalogs'] });
    },
    onError: (err) => toast(errorMessage(err), 'error'),
  });

  const steps = [
    {
      icon: Layers,
      title: 'Bring a metadata source',
      body: 'Install the Cinemeta add-on to populate LAFLIX with real catalogs, artwork and episode guides. Any Stremio-compatible manifest URL works too.',
    },
    {
      icon: Puzzle,
      title: 'Choose your streams',
      body: 'Sources come from stream add-ons you install or from direct-URL and local-library providers you configure. LAFLIX ships no content of its own.',
    },
    {
      icon: ShieldCheck,
      title: 'Play through mpv',
      body: 'Pick a source and LAFLIX hands it to mpv — with torrent streaming, resume tracking and subtitles wired in. Everything stays on this device.',
    },
  ];

  return (
    <div className="relative overflow-hidden">
      <div className="pointer-events-none absolute inset-0 -z-10" aria-hidden="true">
        <div className="absolute -top-40 left-1/2 h-[560px] w-[900px] -translate-x-1/2 rounded-full bg-brand/[0.13] blur-[140px]" />
        <div className="absolute right-0 top-1/3 h-[340px] w-[340px] rounded-full bg-[#3b82f6]/[0.07] blur-[110px]" />
        <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_top,rgba(255,255,255,0.035),transparent_55%)]" />
      </div>

      <div className="container-page pb-20 pt-32 sm:pt-36 lg:pt-40">
        <div className="max-w-3xl">
          <div className="mb-7 flex items-center gap-3">
            <Logo variant="mark" markClassName="h-11 w-11" />
            <div>
              <p className="eyebrow">Welcome to LAFLIX</p>
              <p className="text-sm text-copy-secondary">Open-source streaming, built on your sources.</p>
            </div>
          </div>
          <h1 className="font-display text-[2.5rem] font-extrabold leading-[0.98] tracking-[-0.03em] text-white sm:text-[3.5rem] lg:text-[4.1rem]">
            Your cinema.
            <br />
            <span className="text-white/45">Your sources. Nothing fabricated.</span>
          </h1>
          <p className="mt-5 max-w-2xl text-[1.02rem] leading-relaxed text-copy-secondary">
            LAFLIX is a shell for your own catalogs, stream providers and media files. All of your
            library, progress and settings stay in a local SQLite database on this machine.
          </p>

          {status.addonsInstalled > 0 && status.addonsEnabled === 0 ? (
            <InlineNotice tone="warning" className="mt-6 max-w-2xl">
              You have add-ons installed, but they are all disabled. Enable one from the Add-ons page,
              or check the warning banner — a reachable catalog is needed to fill this page.
            </InlineNotice>
          ) : null}

          <div className="mt-8 flex flex-wrap items-center gap-3">
            <Button
              variant="primary"
              size="lg"
              loading={install.isPending}
              icon={<Sparkles className="h-4 w-4" />}
              onClick={() => install.mutate()}
            >
              Install Cinemeta catalog
            </Button>
            <Link
              to="/addons"
              className="inline-flex h-12 items-center gap-2 rounded-md border border-white/15 bg-white/[0.06] px-5 text-[0.95rem] font-semibold text-white transition-colors hover:bg-white/[0.12]"
            >
              Open Add-on Store
              <ArrowRight className="h-4 w-4" aria-hidden="true" />
            </Link>
            <Link
              to="/settings"
              className="inline-flex h-12 items-center gap-2 rounded-md px-4 text-[0.95rem] font-medium text-copy-secondary transition-colors hover:text-white"
            >
              Configure providers
            </Link>
          </div>
          <p className="mt-4 text-xs text-copy-muted">
            Cinemeta is the public metadata add-on from Stremio. It supplies catalogs and metadata only —
            you choose which stream sources to add.
          </p>
        </div>

        <div className="mt-14 grid gap-4 sm:grid-cols-3">
          {steps.map((step, index) => {
            const Icon = step.icon;
            return (
              <div
                key={step.title}
                className="rounded-xl border border-white/[0.07] bg-white/[0.025] p-5 transition-colors hover:border-white/[0.14] hover:bg-white/[0.04]"
              >
                <div className="flex items-center justify-between">
                  <span className="inline-flex h-10 w-10 items-center justify-center rounded-lg bg-white/[0.07] text-white">
                    <Icon className="h-[18px] w-[18px]" aria-hidden="true" />
                  </span>
                  <span className="font-display text-sm font-bold text-white/25">0{index + 1}</span>
                </div>
                <h3 className="mt-4 font-display text-[1.02rem] font-bold text-white">{step.title}</h3>
                <p className="mt-1.5 text-sm leading-relaxed text-copy-secondary">{step.body}</p>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}

export default function HomePage() {
  const query = useQuery({
    queryKey: ['home'],
    queryFn: api.home.get,
    staleTime: 60_000,
    refetchOnMount: 'always',
  });

  if (query.isLoading) return <HomeSkeleton />;

  if (query.isError || !query.data) {
    return (
      <div className="container-page pb-24 pt-32 sm:pt-36">
        <ErrorState
          title="The projector won't start"
          message={errorMessage(query.error)}
          onRetry={() => void query.refetch()}
          className="mx-auto mt-10 max-w-xl"
        />
      </div>
    );
  }

  const home = query.data;
  const hasContent = home.hero.length > 0 || home.sections.length > 0;

  if (!hasContent) {
    return <Onboarding status={home.status} />;
  }

  return (
    <div>
      {home.hero.length > 0 ? (
        <Hero items={home.hero} />
      ) : (
        <div className="h-[76px] sm:h-[80px]" aria-hidden="true" />
      )}

      <div className="relative z-10 -mt-8 space-y-9 pb-20 sm:space-y-10 lg:-mt-12">
        {home.warnings.length > 0 ? (
          <div className="container-page">
            <InlineNotice tone="warning">
              <div className="min-w-0 space-y-1">
                <p className="font-medium text-warning">Some sources could not be reached</p>
                <ul className="list-inside list-disc space-y-0.5 text-copy-secondary">
                  {home.warnings.slice(0, 4).map((warning) => (
                    <li key={warning}>{warning}</li>
                  ))}
                </ul>
                <button
                  type="button"
                  onClick={() => void query.refetch()}
                  className="mt-1 inline-flex items-center gap-1.5 text-xs font-semibold text-white hover:underline"
                >
                  <RefreshCw className="h-3 w-3" /> Refresh homepage
                </button>
              </div>
            </InlineNotice>
          </div>
        ) : null}

        {home.sections.map((section, index) => (
          <MediaRow
            key={section.id}
            id={section.id}
            title={section.title}
            items={section.items}
            layout={section.layout as SectionLayout}
            seeAllHref={sectionHref(section)}
            priority={index === 0}
          />
        ))}
        {home.sections.length === 0 ? (
          <div className="container-page">
            <InlineNotice>
              Catalogs are connected, but none returned items right now. Try refreshing, or add more
              catalogs from the Add-on Store.
            </InlineNotice>
          </div>
        ) : null}
      </div>
    </div>
  );
}
