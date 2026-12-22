import type {
  AddonManifest,
  AddonStatus,
  ManifestCatalog,
  ManifestResource,
} from '@/types/api';

export type BadgeTone = 'neutral' | 'brand' | 'success' | 'warning' | 'outline' | 'muted' | 'info';

export type ConfigFieldType = 'text' | 'select' | 'boolean';

export interface NormalizedConfigField {
  key: string;
  type: ConfigFieldType;
  title: string;
  options: string[];
  defaultValue: string | boolean;
}

export const CINEMETA_URL = 'https://v3-cinemeta.strem.io/manifest.json';

/** Verified public manifests shown on the empty-state onboarding panel. */
export const CURATED_ADDONS = [
  {
    name: 'Cinemeta',
    url: CINEMETA_URL,
    description: 'Movie & series catalogs and metadata',
  },
  {
    name: 'OpenSubtitles v3',
    url: 'https://opensubtitles-v3.strem.io/manifest.json',
    description: 'Subtitles',
  },
  {
    name: 'WatchHub',
    url: 'https://watchhub.strem.io/manifest.json',
    description: 'Where-to-watch links',
  },
] as const;

/* ---------------------------------------------------------------- resources */

function rawResourceName(resource: ManifestResource | null | undefined): string {
  if (typeof resource === 'string') return resource.trim();
  if (resource && typeof resource === 'object' && typeof resource.name === 'string') {
    return resource.name.trim();
  }
  return '';
}

/**
 * Manifest resources may be plain strings or `{ name, types, idPrefixes }`
 * objects. Registry responses already send names, so both shapes are accepted.
 */
export function normalizeResourceNames(
  resources: Array<ManifestResource | string> | null | undefined,
): string[] {
  if (!Array.isArray(resources)) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const resource of resources) {
    const name = rawResourceName(resource);
    if (!name) continue;
    const key = name.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(name);
  }
  return out;
}

export function manifestResourceNames(manifest: AddonManifest | null | undefined): string[] {
  return normalizeResourceNames(manifest?.resources ?? []);
}

export function hasResource(resourceNames: string[], target: string): boolean {
  const wanted = target.toLowerCase();
  return resourceNames.some((name) => name.toLowerCase() === wanted);
}

/* ---------------------------------------------------------------- catalogs */

export function manifestCatalogNames(catalogs: ManifestCatalog[] | null | undefined): string[] {
  if (!Array.isArray(catalogs)) return [];
  const out: string[] = [];
  for (const catalog of catalogs) {
    const label = catalog.name && catalog.name.trim() ? catalog.name.trim() : catalog.id;
    if (label) out.push(label);
  }
  return out;
}

/** Compact catalog summary, e.g. `3 catalogs: Popular, New, Featured +2 more`. */
export function formatCatalogSummary(names: string[], maxNames = 3): string | null {
  const clean = names.map((name) => name.trim()).filter(Boolean);
  if (clean.length === 0) return null;
  const shown = clean.slice(0, maxNames).join(', ');
  const rest = clean.length - Math.min(clean.length, maxNames);
  return `${clean.length} ${clean.length === 1 ? 'catalog' : 'catalogs'}: ${shown}${
    rest > 0 ? ` +${rest} more` : ''
  }`;
}

/* ----------------------------------------------------------- status/source */

const STATUS_META: Record<AddonStatus, { label: string; tone: BadgeTone }> = {
  connected: { label: 'Connected', tone: 'success' },
  degraded: { label: 'Degraded', tone: 'warning' },
  unreachable: { label: 'Unreachable', tone: 'brand' },
  disabled: { label: 'Disabled', tone: 'muted' },
};

export function addonStatusInfo(status: AddonStatus | string | null | undefined): {
  label: string;
  tone: BadgeTone;
} {
  if (status && status in STATUS_META) return STATUS_META[status as AddonStatus];
  return { label: 'Unknown', tone: 'muted' };
}

export function addonSourceInfo(source: string | null | undefined): {
  label: string;
  tone: BadgeTone;
} {
  const value = (source ?? '').trim().toLowerCase();
  if (value === 'curated') return { label: 'Curated', tone: 'outline' };
  if (value === 'official') return { label: 'Official', tone: 'neutral' };
  if (value === 'community') return { label: 'Community', tone: 'muted' };
  if (!value) return { label: 'Listing', tone: 'outline' };
  return { label: value.charAt(0).toUpperCase() + value.slice(1), tone: 'outline' };
}

/* ------------------------------------------------------------------ config */

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function toOptionStrings(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  const out: string[] = [];
  for (const entry of value) {
    if (typeof entry === 'string') {
      const trimmed = entry.trim();
      if (trimmed) out.push(trimmed);
      continue;
    }
    if (typeof entry === 'number' || typeof entry === 'boolean') {
      out.push(String(entry));
      continue;
    }
    if (isRecord(entry) && typeof entry.value === 'string') {
      const trimmed = entry.value.trim();
      if (trimmed) out.push(trimmed);
    }
  }
  return out;
}

function normalizeFieldType(rawType: unknown, hasOptions: boolean): ConfigFieldType {
  const value = typeof rawType === 'string' ? rawType.trim().toLowerCase() : '';
  if (value === 'boolean' || value === 'bool' || value === 'checkbox' || value === 'toggle' || value === 'switch') {
    return 'boolean';
  }
  if (hasOptions) return 'select';
  return 'text';
}

function coerceDefault(type: ConfigFieldType, raw: unknown, options: string[]): string | boolean {
  if (type === 'boolean') {
    if (typeof raw === 'boolean') return raw;
    if (typeof raw === 'string') {
      const normalized = raw.trim().toLowerCase();
      return normalized === 'true' || normalized === '1';
    }
    return Boolean(raw);
  }
  let value = '';
  if (typeof raw === 'string') value = raw;
  else if (typeof raw === 'number' || typeof raw === 'boolean') value = String(raw);
  if (type === 'select' && options.length > 0 && !options.includes(value)) {
    return options[0] ?? '';
  }
  return value;
}

function buildArrayField(entry: unknown): NormalizedConfigField | null {
  if (typeof entry === 'string') {
    const key = entry.trim();
    if (!key) return null;
    return { key, type: 'text', title: key, options: [], defaultValue: '' };
  }
  if (!isRecord(entry)) return null;
  const rawKey =
    typeof entry.key === 'string'
      ? entry.key
      : typeof entry.name === 'string'
        ? entry.name
        : '';
  const key = rawKey.trim();
  if (!key) return null;
  const options = toOptionStrings(entry.options ?? entry.choices ?? entry.values);
  const type = normalizeFieldType(
    entry.type ?? (typeof entry.default === 'boolean' ? 'boolean' : undefined),
    options.length > 0,
  );
  const title = typeof entry.title === 'string' && entry.title.trim() ? entry.title.trim() : key;
  return {
    key,
    type,
    title,
    options,
    defaultValue: coerceDefault(type, entry.default, options),
  };
}

function buildMapField(key: string, spec: unknown): NormalizedConfigField | null {
  const trimmedKey = key.trim();
  if (!trimmedKey) return null;
  if (isRecord(spec)) {
    const options = toOptionStrings(spec.options ?? spec.choices ?? spec.values);
    const rawType = spec.type ?? (typeof spec.default === 'boolean' ? 'boolean' : undefined);
    const type = normalizeFieldType(rawType, options.length > 0);
    const title = typeof spec.title === 'string' && spec.title.trim() ? spec.title.trim() : trimmedKey;
    return {
      key: trimmedKey,
      type,
      title,
      options,
      defaultValue: coerceDefault(type, spec.default, options),
    };
  }
  if (typeof spec === 'boolean') {
    return { key: trimmedKey, type: 'boolean', title: trimmedKey, options: [], defaultValue: spec };
  }
  const defaultValue =
    typeof spec === 'string'
      ? spec
      : typeof spec === 'number'
        ? String(spec)
        : '';
  return { key: trimmedKey, type: 'text', title: trimmedKey, options: [], defaultValue };
}

/**
 * `manifest.config` is non-standard across Stremio add-ons: it can be an array
 * of `{ key, type, title, default, options }`, a map of key → descriptor, or
 * a plain map of key → default value. All three collapse to one field list.
 */
export function normalizeConfigFields(config: unknown): NormalizedConfigField[] {
  const out: NormalizedConfigField[] = [];
  const seen = new Set<string>();
  const push = (field: NormalizedConfigField | null) => {
    if (!field || seen.has(field.key)) return;
    seen.add(field.key);
    out.push(field);
  };

  if (Array.isArray(config)) {
    for (const entry of config) push(buildArrayField(entry));
    return out;
  }
  if (isRecord(config)) {
    for (const [key, spec] of Object.entries(config)) push(buildMapField(key, spec));
  }
  return out;
}

export function coerceFieldValue(
  field: NormalizedConfigField,
  raw: unknown,
): string | boolean {
  if (field.type === 'boolean') {
    if (typeof raw === 'boolean') return raw;
    if (typeof raw === 'string') {
      const normalized = raw.trim().toLowerCase();
      if (normalized === 'false' || normalized === '0' || normalized === '' || normalized === 'off' || normalized === 'no') {
        return false;
      }
      return true;
    }
    return Boolean(raw);
  }
  if (raw === null || raw === undefined) {
    return typeof field.defaultValue === 'string' ? field.defaultValue : '';
  }
  if (typeof raw === 'string') return raw;
  if (typeof raw === 'number' || typeof raw === 'boolean') return String(raw);
  try {
    return JSON.stringify(raw);
  } catch {
    return '';
  }
}

export function stringifyConfigValue(value: unknown): string {
  if (value === null || value === undefined) return '';
  if (typeof value === 'string') return value;
  if (typeof value === 'number' || typeof value === 'boolean') return String(value);
  try {
    return JSON.stringify(value);
  } catch {
    return String(value);
  }
}
