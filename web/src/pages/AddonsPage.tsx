import { useEffect, useMemo, useRef, useState } from 'react';
import { Plus, RefreshCw, Search, Trash2 } from 'lucide-react';
import clsx from 'clsx';
import { fetchRegistry, registrySearchUrl, type RegistryAddon } from '@/lib/addons';
import { useStore } from '@/lib/store';
import type { InstalledAddon } from '@/lib/types';
import { Spinner, Toggle } from '@/components/common';

type BrowseFilter = 'all' | 'catalogs' | 'streams' | 'subtitles';

function hasResource(manifest: RegistryAddon['manifest'], name: string): boolean {
  return (manifest.resources || []).some((r) => (typeof r === 'string' ? r === name : r?.name === name));
}

function tagList(manifest: RegistryAddon['manifest']): string[] {
  const tags: string[] = [];
  if ((manifest.catalogs || []).length > 0) tags.push('Catalogs');
  if (hasResource(manifest, 'meta')) tags.push('Metadata');
  if (hasResource(manifest, 'stream')) tags.push('Streams');
  if (hasResource(manifest, 'subtitles')) tags.push('Subtitles');
  return tags;
}

export default function AddonsPage() {
  const { addons, installAddon, removeAddon, toggleAddon, toast } = useStore();
  const [url, setUrl] = useState('');
  const [installing, setInstalling] = useState(false);
  const [installError, setInstallError] = useState<string | null>(null);
  const [registry, setRegistry] = useState<RegistryAddon[]>([]);
  const [registryLoading, setRegistryLoading] = useState(true);
  const [registryError, setRegistryError] = useState<string | null>(null);
  const [browseQuery, setBrowseQuery] = useState('');
  const [browseFilter, setBrowseFilter] = useState<BrowseFilter>('all');
  const [limit, setLimit] = useState(24);
  const [busyId, setBusyId] = useState<string | null>(null);
  const mounted = useRef(true);

  const loadRegistry = () => {
    setRegistryLoading(true);
    setRegistryError(null);
    fetchRegistry().then((list) => {
      if (!mounted.current) return;
      setRegistry(list);
      setRegistryLoading(false);
    }).catch((err) => {
      if (!mounted.current) return;
      setRegistryError(err instanceof Error ? err.message : 'Could not load the community add-on list');
      setRegistryLoading(false);
    });
  };

  useEffect(() => {
    mounted.current = true;
    loadRegistry();
    return () => { mounted.current = false; };
  }, []);

  const installByUrl = async (input: string) => {
    const value = input.trim();
    if (!value) return;
    setInstalling(true);
    setInstallError(null);
    try {
      const addon = await installAddon(value);
      toast(`${addon.manifest.name} installed`);
      setUrl('');
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Could not install that add-on';
      setInstallError(msg);
      toast(msg, 'err');
    } finally {
      setInstalling(false);
    }
  };

  const installedIds = useMemo(() => new Set(addons.map((a) => a.manifest.id)), [addons]);
  const installedUrls = useMemo(() => new Set(addons.map((a) => a.url)), [addons]);

  const filteredRegistry = useMemo(() => {
    const q = browseQuery.trim().toLowerCase();
    return registry.filter((r) => {
      if (browseFilter === 'catalogs' && (r.manifest.catalogs || []).length === 0) return false;
      if (browseFilter === 'streams' && !hasResource(r.manifest, 'stream')) return false;
      if (browseFilter === 'subtitles' && !hasResource(r.manifest, 'subtitles')) return false;
      if (!q) return true;
      return `${r.manifest.name} ${r.manifest.description || ''} ${r.manifest.id}`.toLowerCase().includes(q);
    });
  }, [registry, browseQuery, browseFilter]);

  const installRegistryAddon = async (r: RegistryAddon) => {
    setBusyId(r.manifest.id);
    try {
      const addon = await installAddon(registrySearchUrl(r));
      toast(`${addon.manifest.name} installed`);
    } catch (err) {
      toast(err instanceof Error ? err.message : 'Install failed', 'err');
    } finally {
      setBusyId(null);
    }
  };

  const isInstalled = (r: RegistryAddon) => installedIds.has(r.manifest.id) || installedUrls.has(registrySearchUrl(r));

  return (
    <div className="container-page pb-20 pt-[92px]">
      <h1 className="page-title">Add-ons</h1>
      <p className="page-sub">Stremio-compatible add-ons supply catalogs, metadata, streams and subtitles. LAFLIX only reads their JSON — add-on code is never executed.</p>

      <form
        className="mt-5 flex max-w-[760px] flex-col gap-2 sm:flex-row"
        onSubmit={(e) => { e.preventDefault(); void installByUrl(url); }}
      >
        <div className="relative flex-1">
          <Search size={16} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-dim" />
          <input
            value={url}
            onChange={(e) => { setUrl(e.target.value); setInstallError(null); }}
            placeholder="https://addon.example/manifest.json"
            className="input pl-9"
            aria-label="Add-on manifest URL"
          />
        </div>
        <button type="submit" disabled={installing || !url.trim()} className="btn-primary shrink-0 px-5">
          {installing ? <Spinner size={15} className="text-black" /> : <Plus size={17} />} Install
        </button>
      </form>
      {installError && <p className="mt-2 max-w-[760px] rounded-[6px] border border-err/25 bg-err/[0.07] px-3 py-2 text-[0.84rem] text-err">{installError}</p>}

      <div className="mt-8">
        <div className="flex items-baseline gap-2.5">
          <h2 className="text-[1.3rem] font-semibold text-white">Installed</h2>
          <span className="rounded-full bg-white/10 px-2 py-0.5 text-[0.72rem] text-muted">{addons.length}</span>
        </div>
        {addons.length === 0 ? (
          <div className="mt-4 rounded-[10px] border border-dashed border-white/12 px-5 py-8 text-center text-[0.9rem] text-muted">
            No add-ons installed yet. Paste a manifest URL above or install one from the community browser below.
          </div>
        ) : (
          <div className="mt-3 space-y-2">
            {addons.map((a) => (
              <InstalledRow key={a.url} addon={a} onToggle={() => toggleAddon(a.manifest.id)} onRemove={() => { removeAddon(a.manifest.id); toast(`${a.manifest.name} removed`); }} />
            ))}
          </div>
        )}
      </div>

      <div className="mt-9">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-baseline gap-2.5">
            <h2 className="text-[1.3rem] font-semibold text-white">Add-on browser</h2>
            <span className="text-[0.78rem] text-dim">{registry.length} community add-ons</span>
          </div>
          <button type="button" onClick={loadRegistry} disabled={registryLoading} className="btn-ghost px-3.5 py-1.5 text-[0.82rem]">
            <RefreshCw size={14} className={clsx(registryLoading && 'animate-spin')} /> Refresh
          </button>
        </div>

        <div className="mt-3 flex flex-wrap items-center gap-2">
          <div className="relative min-w-[220px] flex-1 sm:max-w-[340px]">
            <Search size={15} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-dim" />
            <input
              value={browseQuery}
              onChange={(e) => { setBrowseQuery(e.target.value); setLimit(24); }}
              placeholder="Search community add-ons…"
              className="input py-1.5 pl-8 text-[0.86rem]"
            />
          </div>
          {(['all', 'catalogs', 'streams', 'subtitles'] as BrowseFilter[]).map((f) => (
            <button
              key={f}
              type="button"
              onClick={() => { setBrowseFilter(f); setLimit(24); }}
              className={clsx(
                'rounded-[5px] px-3 py-1.5 text-[0.8rem] font-semibold transition',
                browseFilter === f ? 'bg-white text-[#141414]' : 'bg-white/[0.07] text-copy hover:bg-white/[0.13]',
              )}
            >
              {f === 'all' ? 'All' : f === 'catalogs' ? 'Catalogs' : f === 'streams' ? 'Streams' : 'Subtitles'}
            </button>
          ))}
        </div>

        {registryLoading ? (
          <div className="flex items-center justify-center gap-3 py-14 text-[0.9rem] text-muted"><Spinner /> Loading community add-ons…</div>
        ) : registryError ? (
          <div className="mt-4 rounded-[8px] border border-err/25 bg-err/[0.06] px-4 py-4 text-[0.88rem] text-err">{registryError}</div>
        ) : filteredRegistry.length === 0 ? (
          <p className="mt-6 text-[0.9rem] text-muted">No add-ons match that search.</p>
        ) : (
          <>
            <div className="mt-4 grid gap-3 md:grid-cols-2">
              {filteredRegistry.slice(0, limit).map((r) => (
                <RegistryCard key={r.manifest.id + r.transportUrl} addon={r} installed={isInstalled(r)} busy={busyId === r.manifest.id} onInstall={() => void installRegistryAddon(r)} />
              ))}
            </div>
            {filteredRegistry.length > limit && (
              <div className="mt-5 flex justify-center">
                <button type="button" onClick={() => setLimit((l) => l + 24)} className="btn-ghost">Show more add-ons</button>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}

function AddonLogo({ manifest, size = 44 }: { manifest: InstalledAddon['manifest']; size?: number }) {
  const [broken, setBroken] = useState(false);
  if (manifest.logo && !broken) {
    return (
      <span className="flex shrink-0 items-center justify-center overflow-hidden rounded-[8px] border border-white/10 bg-[#151515]" style={{ width: size, height: size }}>
        <img src={manifest.logo} alt="" referrerPolicy="no-referrer" className="h-full w-full object-cover" onError={() => setBroken(true)} />
      </span>
    );
  }
  return (
    <span className="flex shrink-0 items-center justify-center rounded-[8px] border border-white/10 bg-[#1f1f1f] font-display text-white/80" style={{ width: size, height: size, fontSize: size * 0.4 }}>
      {(manifest.name || '?').slice(0, 1).toUpperCase()}
    </span>
  );
}

function InstalledRow({ addon, onToggle, onRemove }: { addon: InstalledAddon; onToggle: () => void; onRemove: () => void }) {
  const m = addon.manifest;
  return (
    <div className="flex items-start gap-3.5 rounded-[10px] border border-white/[0.08] bg-surface px-3.5 py-3 sm:items-center">
      <AddonLogo manifest={m} />
      <div className="min-w-0 flex-1">
        <p className="flex flex-wrap items-center gap-2">
          <span className="text-[0.98rem] font-semibold text-white">{m.name}</span>
          {m.version && <span className="rounded border border-white/12 bg-white/[0.06] px-1.5 py-[1px] text-[0.68rem] text-muted">v{m.version}</span>}
        </p>
        <p className="mt-0.5 truncate text-[0.75rem] text-dim">{(m.types || []).join(' · ')} · {addon.url}</p>
        {m.description && <p className="mt-1 text-[0.82rem] leading-snug text-muted">{m.description}</p>}
      </div>
      <div className="flex shrink-0 items-center gap-2.5">
        <Toggle checked={addon.enabled} onChange={onToggle} label={`Enable ${m.name}`} />
        <button type="button" onClick={onRemove} aria-label={`Remove ${m.name}`} className="flex h-8 w-8 items-center justify-center rounded-md text-muted transition hover:bg-white/10 hover:text-white">
          <Trash2 size={16} />
        </button>
      </div>
    </div>
  );
}

function RegistryCard({ addon, installed, busy, onInstall }: { addon: RegistryAddon; installed: boolean; busy: boolean; onInstall: () => void }) {
  const m = addon.manifest;
  return (
    <div className="flex flex-col rounded-[10px] border border-white/[0.08] bg-surface p-3.5 transition hover:border-white/20">
      <div className="flex items-start gap-3">
        <AddonLogo manifest={m} size={40} />
        <div className="min-w-0 flex-1">
          <p className="truncate text-[0.95rem] font-semibold text-white">{m.name}</p>
          <p className="truncate text-[0.72rem] text-dim">{m.id}</p>
        </div>
        <button
          type="button"
          disabled={installed || busy}
          onClick={onInstall}
          className={clsx('shrink-0 rounded-[6px] px-3.5 py-1.5 text-[0.82rem] font-semibold transition', installed ? 'cursor-default bg-white/[0.06] text-muted' : 'bg-white text-[#141414] hover:bg-white/85')}
        >
          {installed ? 'Installed' : busy ? 'Installing…' : 'Install'}
        </button>
      </div>
      <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
        {tagList(m).map((t) => (
          <span key={t} className="rounded-[4px] bg-white/[0.08] px-2 py-[2px] text-[0.68rem] font-medium text-copy">{t}</span>
        ))}
        <span className="text-[0.7rem] text-dim">{(m.types || []).join(', ')}</span>
      </div>
      {m.description && <p className="line-clamp-2 mt-2 text-[0.82rem] leading-snug text-muted">{m.description}</p>}
    </div>
  );
}
