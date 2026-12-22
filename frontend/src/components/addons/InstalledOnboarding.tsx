import { Compass, Film, Plus, Puzzle, Subtitles, Tv, type LucideIcon } from 'lucide-react';
import { Button } from '@/components/ui/Button';
import { CURATED_ADDONS, CINEMETA_URL } from './addonUtils';
import { InstallUrlBar } from './InstallUrlBar';
import { useInstallAddon } from './useAddonActions';

const QUICK_INSTALL_ICONS: Record<string, LucideIcon> = {
  [CINEMETA_URL]: Film,
  'https://opensubtitles-v3.strem.io/manifest.json': Subtitles,
  'https://watchhub.strem.io/manifest.json': Tv,
};

function QuickInstallCard({
  name,
  url,
  description,
}: {
  name: string;
  url: string;
  description: string;
}) {
  const install = useInstallAddon();
  const Icon = QUICK_INSTALL_ICONS[url] ?? Puzzle;
  const shortUrl = url.replace(/^https?:\/\//, '');

  return (
    <div className="flex flex-col rounded-xl border border-white/[0.07] bg-ink-card/70 p-4 transition-colors duration-200 hover:border-white/[0.16] hover:bg-ink-card">
      <div className="flex items-center gap-3">
        <span className="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-lg border border-white/[0.06] bg-ink-raised text-white/80">
          <Icon className="h-[18px] w-[18px]" aria-hidden="true" />
        </span>
        <div className="min-w-0">
          <p className="font-display text-sm font-bold leading-tight text-white">{name}</p>
          <p className="mt-0.5 truncate font-mono text-[0.68rem] text-copy-muted" title={url}>
            {shortUrl}
          </p>
        </div>
      </div>
      <p className="mt-3 flex-1 text-sm leading-relaxed text-copy-secondary">{description}</p>
      <Button
        className="mt-4 w-full"
        variant="secondary"
        size="sm"
        loading={install.isPending}
        icon={<Plus className="h-3.5 w-3.5" aria-hidden="true" />}
        onClick={() => install.mutate(url)}
      >
        Install
      </Button>
    </div>
  );
}

/**
 * Zero-installed onboarding: explains what add-ons supply, offers three
 * verified public manifests plus the generic manifest URL installer.
 */
export function InstalledOnboarding({ onBrowse }: { onBrowse: () => void }) {
  return (
    <section className="relative overflow-hidden rounded-2xl border border-white/[0.07] bg-white/[0.02] p-5 sm:p-8 lg:p-10">
      <div className="pointer-events-none absolute inset-0" aria-hidden="true">
        <div className="absolute -right-24 -top-32 h-80 w-80 rounded-full bg-brand/[0.10] blur-[110px]" />
        <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_top_left,rgba(255,255,255,0.05),transparent_58%)]" />
      </div>

      <div className="relative">
        <div className="flex flex-col gap-5 lg:flex-row lg:items-start lg:justify-between">
          <div className="max-w-2xl">
            <span className="inline-flex h-12 w-12 items-center justify-center rounded-xl border border-white/10 bg-white/[0.06] text-white">
              <Puzzle className="h-5 w-5" aria-hidden="true" />
            </span>
            <h2 className="mt-5 font-display text-2xl font-extrabold tracking-[-0.02em] text-white sm:text-3xl">
              No add-ons installed yet
            </h2>
            <p className="mt-2.5 text-sm leading-relaxed text-copy-secondary sm:text-[0.95rem]">
              Add-ons supply LAFLIX with catalogs, metadata, streams and subtitles. Each one is a
              Stremio-compatible JSON manifest fetched over HTTP — no add-on code runs inside
              LAFLIX. Install from a manifest URL, or start with one of the verified public
              manifests below.
            </p>
          </div>
          <Button
            variant="secondary"
            icon={<Compass className="h-4 w-4" aria-hidden="true" />}
            onClick={onBrowse}
            className="self-start"
          >
            Browse registry
          </Button>
        </div>

        <div className="mt-7">
          <p className="eyebrow">Quick install · verified public manifests</p>
          <div className="mt-3 grid gap-3 sm:grid-cols-3">
            {CURATED_ADDONS.map((item) => (
              <QuickInstallCard
                key={item.url}
                name={item.name}
                url={item.url}
                description={item.description}
              />
            ))}
          </div>
        </div>

        <div className="mt-7">
          <p className="eyebrow">Or install from a URL</p>
          <InstallUrlBar className="mt-3" />
        </div>
      </div>
    </section>
  );
}
