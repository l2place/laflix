import type { ProviderKind, ProviderRecord, ProviderUpsert } from '@/types/api';

export interface EntryDraft {
  matchId: string;
  mediaType: string;
  season: string;
  episode: string;
  url: string;
  quality: string;
  language: string;
}

export interface ProviderFormState {
  kind: ProviderKind;
  name: string;
  priority: string;
  enabled: boolean;
  mode: string;
  urlTemplate: string;
  quality: string;
  language: string;
  entries: EntryDraft[];
  roots: string[];
  recursive: boolean;
}

export function asRecord(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

export function asString(value: unknown): string {
  return typeof value === 'string' ? value : '';
}

function asNumberString(value: unknown): string {
  return typeof value === 'number' && Number.isFinite(value) ? String(value) : '';
}

export function asStringArray(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((item): item is string => typeof item === 'string') : [];
}

export function emptyEntry(): EntryDraft {
  return { matchId: '', mediaType: '', season: '', episode: '', url: '', quality: '', language: '' };
}

function readEntries(value: unknown): EntryDraft[] {
  if (!Array.isArray(value)) return [];
  const entries: EntryDraft[] = [];
  for (const raw of value) {
    const record = asRecord(raw);
    entries.push({
      matchId: asString(record.matchId),
      mediaType: asString(record.mediaType),
      season: asNumberString(record.season),
      episode: asNumberString(record.episode),
      url: asString(record.url),
      quality: asString(record.quality),
      language: asString(record.language),
    });
  }
  return entries;
}

export function initialProviderForm(provider: ProviderRecord | null): ProviderFormState {
  const config = asRecord(provider?.config);
  const kind: ProviderKind = provider?.kind === 'localLibrary' ? 'localLibrary' : 'directUrl';
  return {
    kind,
    name: provider?.name ?? '',
    priority: String(provider?.priority ?? 0),
    enabled: provider?.enabled ?? true,
    mode: asString(config.mode) || 'auto',
    urlTemplate: asString(config.urlTemplate),
    quality: asString(config.quality),
    language: asString(config.language),
    entries: readEntries(config.entries),
    roots: asStringArray(config.roots),
    recursive: typeof config.recursive === 'boolean' ? config.recursive : true,
  };
}

function startsWithHttp(value: string): boolean {
  const lower = value.toLowerCase();
  return lower.startsWith('http://') || lower.startsWith('https://');
}

export function buildProviderUpsert(
  form: ProviderFormState,
  provider: ProviderRecord | null,
): { ok: true; body: ProviderUpsert } | { ok: false; error: string } {
  const name = form.name.trim();
  if (!name) return { ok: false, error: 'Name is required.' };

  const priorityRaw = form.priority.trim();
  const priority = priorityRaw === '' ? 0 : Number(priorityRaw);
  if (!Number.isFinite(priority) || !Number.isInteger(priority)) {
    return { ok: false, error: 'Priority must be a whole number.' };
  }

  if (form.kind === 'directUrl') {
    const urlTemplate = form.urlTemplate.trim();
    if (urlTemplate && !startsWithHttp(urlTemplate)) {
      return { ok: false, error: 'URL template must start with http:// or https://.' };
    }

    const entries = form.entries.filter((entry) =>
      [entry.matchId, entry.mediaType, entry.season, entry.episode, entry.url, entry.quality, entry.language].some(
        (value) => value.trim() !== '',
      ),
    );
    if (!urlTemplate && entries.length === 0) {
      return { ok: false, error: 'Add a URL template or at least one per-title entry.' };
    }

    const builtEntries: Record<string, unknown>[] = [];
    for (let index = 0; index < entries.length; index += 1) {
      const entry = entries[index];
      if (!entry) continue;
      const matchId = entry.matchId.trim();
      const url = entry.url.trim();
      if (!matchId) return { ok: false, error: `Entry ${index + 1}: match ID is required.` };
      if (!url) return { ok: false, error: `Entry ${index + 1}: URL is required.` };
      if (!startsWithHttp(url)) {
        return { ok: false, error: `Entry ${index + 1}: URL must start with http:// or https://.` };
      }

      const seasonRaw = entry.season.trim();
      const episodeRaw = entry.episode.trim();
      const season = seasonRaw === '' ? null : Number(seasonRaw);
      const episode = episodeRaw === '' ? null : Number(episodeRaw);
      if (season !== null && (!Number.isInteger(season) || season < 0)) {
        return { ok: false, error: `Entry ${index + 1}: season must be a whole number.` };
      }
      if (episode !== null && (!Number.isInteger(episode) || episode < 0)) {
        return { ok: false, error: `Entry ${index + 1}: episode must be a whole number.` };
      }

      builtEntries.push({
        matchId,
        mediaType: entry.mediaType.trim() || null,
        season,
        episode,
        url,
        quality: entry.quality.trim() || null,
        language: entry.language.trim() || null,
      });
    }

    const existingHeaders = provider ? asRecord(provider.config).headers : undefined;
    const headers = Array.isArray(existingHeaders) ? existingHeaders : [];
    const config: Record<string, unknown> = {
      urlTemplate: urlTemplate || null,
      entries: builtEntries,
      mode: form.mode || 'auto',
      quality: form.quality.trim() || null,
      language: form.language.trim() || null,
      headers,
    };
    return { ok: true, body: { kind: 'directUrl', name, config, enabled: form.enabled, priority } };
  }

  const roots = form.roots.map((root) => root.trim()).filter(Boolean);
  if (roots.length === 0) {
    return { ok: false, error: 'Add at least one library folder path.' };
  }
  const config: Record<string, unknown> = { roots, recursive: form.recursive };
  return { ok: true, body: { kind: 'localLibrary', name, config, enabled: form.enabled, priority } };
}
