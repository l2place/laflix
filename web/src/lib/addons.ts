import { normalizeUrl, parseSize } from './format';
import type { CatalogDef, CatalogResult, InstalledAddon, Manifest, MetaItem, Subtitle, Stream } from './types';

const cache = new Map<string, { at: number; data: unknown }>();
const CACHE_TTL = 5 * 60 * 1000;

export class AddonError extends Error {
  constructor(message: string) { super(message); this.name = 'AddonError'; }
}

export async function getJson<T>(url: string, timeoutMs = 15000): Promise<T> {
  const hit = cache.get(url);
  if (hit && Date.now() - hit.at < CACHE_TTL) return hit.data as T;
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    const res = await fetch(url, { signal: ctrl.signal, headers: { Accept: 'application/json' } });
    if (!res.ok) throw new AddonError(`HTTP ${res.status}`);
    const data = (await res.json()) as T;
    cache.set(url, { at: Date.now(), data });
    return data;
  } catch (err) {
    if (err instanceof AddonError) throw err;
    if ((err as Error)?.name === 'AbortError') throw new AddonError('Request timed out');
    throw new AddonError('Network or CORS error');
  } finally {
    clearTimeout(timer);
  }
}

export function installUrlToManifestUrl(input: string): string {
  const u = normalizeUrl(input);
  if (!u) return '';
  try {
    const parsed = new URL(u);
    if (parsed.pathname.endsWith('.json')) return parsed.toString();
    const path = parsed.pathname.replace(/\/$/, '');
    return `${parsed.protocol}//${parsed.host}${path}/manifest.json`;
  } catch {
    return '';
  }
}

export function baseUrlOf(addonUrl: string): string {
  return addonUrl.replace(/\/manifest\.json(\?.*)?$/i, '').replace(/\/$/, '');
}

export async function fetchManifest(input: string): Promise<{ url: string; manifest: Manifest }> {
  const manifestUrl = installUrlToManifestUrl(input);
  if (!manifestUrl) throw new AddonError('That does not look like a valid add-on URL.');
  const manifest = await getJson<Manifest>(manifestUrl, 12000);
  if (!manifest || typeof manifest !== 'object' || !manifest.id || !manifest.name) {
    throw new AddonError('The URL did not return a Stremio add-on manifest.');
  }
  if (!Array.isArray(manifest.types)) manifest.types = [];
  return { url: manifestUrl, manifest };
}

export function supportsResource(manifest: Manifest, resource: string, type?: string, id?: string): boolean {
  const res = manifest.resources;
  if (!res || !res.length) return false;
  for (const entry of res) {
    if (typeof entry === 'string') {
      if (entry === resource) return true;
      continue;
    }
    if (entry?.name !== resource) continue;
    if (type && entry.types && entry.types.length && !entry.types.includes(type)) continue;
    if (id && entry.idPrefixes && entry.idPrefixes.length) {
      const prefix = entry.idPrefixes.find((p) => id.startsWith(p));
      if (!prefix) continue;
    }
    return true;
  }
  return false;
}

export function catalogExtras(catalog: CatalogDef): string[] {
  return (catalog.extra || []).map((e) => e.name);
}

export function buildCatalogUrl(addon: InstalledAddon, catalog: CatalogDef, extras: Record<string, string | number | boolean | undefined> = {}): string {
  const defs = catalog.extra || [];
  const parts: string[] = [];
  for (const def of defs) {
    let value = extras[def.name];
    if (def.name === 'search' && def.isRequired === undefined) {
      // Some catalogs expose search without marking it required; an empty search means "skip".
    }
    if (value === undefined || value === null || value === '' || value === false) continue;
    const str = String(value);
    parts.push(`${encodeURIComponent(def.name)}=${encodeURIComponent(str)}`);
  }
  const extraStr = parts.join('&');
  return `${baseUrlOf(addon.url)}/catalog/${encodeURIComponent(catalog.type)}/${encodeURIComponent(catalog.id)}${extraStr ? '/' + extraStr : ''}.json`;
}

export async function fetchCatalog(addon: InstalledAddon, catalog: CatalogDef, extras: Record<string, string | number | boolean | undefined> = {}): Promise<CatalogResult> {
  const url = buildCatalogUrl(addon, catalog, extras);
  const data = await getJson<{ metas?: MetaItem[]; hasMore?: boolean }>(url, 15000);
  const metas = Array.isArray(data?.metas) ? data.metas : [];
  return { metas, hasMore: Boolean(data?.hasMore) };
}

function manifestOf(addon: InstalledAddon): InstalledAddon { return addon; }

export function allCatalogs(addons: InstalledAddon[]): Array<{ addon: InstalledAddon; catalog: CatalogDef }> {
  const out: Array<{ addon: InstalledAddon; catalog: CatalogDef }> = [];
  for (const addon of addons) {
    if (!addon.enabled) continue;
    for (const catalog of addon.manifest.catalogs || []) {
      out.push({ addon: manifestOf(addon), catalog });
    }
  }
  return out;
}

export function addonSupports(addon: InstalledAddon, resource: string, type: string, id: string): boolean {
  return supportsResource(addon.manifest, resource, type, id);
}

export async function fetchMeta(addons: InstalledAddon[], type: string, id: string): Promise<MetaItem | null> {
  const candidates = addons.filter((a) => a.enabled && addonSupports(a, 'meta', type, id));
  for (const addon of candidates) {
    try {
      const data = await getJson<{ meta?: MetaItem }>(`${baseUrlOf(addon.url)}/meta/${encodeURIComponent(type)}/${encodeURIComponent(id)}.json`, 12000);
      if (data?.meta) return data.meta;
    } catch { /* try the next provider */ }
  }
  return null;
}

export async function fetchStreams(addons: InstalledAddon[], type: string, id: string): Promise<Stream[]> {
  const candidates = addons.filter((a) => a.enabled && addonSupports(a, 'stream', type, id));
  const results = await Promise.allSettled(
    candidates.map(async (addon) => {
      const data = await getJson<{ streams?: Stream[] }>(`${baseUrlOf(addon.url)}/stream/${encodeURIComponent(type)}/${encodeURIComponent(id)}.json`, 20000);
      return (data?.streams || []).map((s) => ({ ...s, addonName: addon.manifest.name, addonId: addon.manifest.id }));
    }),
  );
  return results.flatMap((r) => (r.status === 'fulfilled' ? r.value : []));
}

export async function fetchSubtitles(addons: InstalledAddon[], type: string, id: string): Promise<Subtitle[]> {
  const candidates = addons.filter((a) => a.enabled && addonSupports(a, 'subtitles', type, id));
  const results = await Promise.allSettled(
    candidates.map(async (addon) => {
      const data = await getJson<{ subtitles?: Array<{ id?: string; url: string; lang: string }> }>(`${baseUrlOf(addon.url)}/subtitles/${encodeURIComponent(type)}/${encodeURIComponent(id)}.json`, 15000);
      return (data?.subtitles || []).map((s, i) => ({ id: s.id || `${addon.manifest.id}:${i}`, url: s.url, lang: s.lang || 'unknown', addonName: addon.manifest.name }));
    }),
  );
  return results.flatMap((r) => (r.status === 'fulfilled' ? r.value : []));
}

export function searchCapableCatalog(catalog: CatalogDef): boolean {
  return (catalog.extra || []).some((e) => e.name === 'search');
}

export async function searchCatalogs(addons: InstalledAddon[], query: string): Promise<MetaItem[]> {
  const q = query.trim();
  if (!q) return [];
  const sources = allCatalogs(addons).filter((s) => searchCapableCatalog(s.catalog));
  const seen = new Set<string>();
  const out: MetaItem[] = [];
  const results = await Promise.allSettled(
    sources.slice(0, 16).map(async ({ addon, catalog }) => {
      const res = await fetchCatalog(addon, catalog, { search: q });
      return res.metas;
    }),
  );
  for (const r of results) {
    if (r.status !== 'fulfilled') continue;
    for (const m of r.value) {
      const key = `${m.type}:${m.id}`;
      if (seen.has(key)) continue;
      seen.add(key);
      out.push(m);
    }
  }
  return out;
}

export interface RegistryAddon {
  transportUrl: string;
  transportName?: string;
  manifest: Manifest;
}

let registryPromise: Promise<RegistryAddon[]> | null = null;
export function fetchRegistry(): Promise<RegistryAddon[]> {
  if (!registryPromise) {
    registryPromise = getJson<RegistryAddon[]>('https://api.strem.io/addonscollection.json', 20000)
      .then((list) => (Array.isArray(list) ? list.filter((a) => a?.manifest?.id && a?.transportUrl) : []))
      .catch((err) => { registryPromise = null; throw err; });
  }
  return registryPromise;
}

export function registrySearchUrl(addon: RegistryAddon): string {
  return installUrlToManifestUrl(addon.transportUrl);
}

export function streamKinds(streams: Stream[]): Stream[] {
  return streams;
}

export function sortStreamsBySize(a: Stream, b: Stream): number {
  return parseSize((a.title || '').match(/([\d.]+\s*(?:GB|MB))/i)?.[1]) - parseSize((b.title || '').match(/([\d.]+\s*(?:GB|MB))/i)?.[1]);
}
