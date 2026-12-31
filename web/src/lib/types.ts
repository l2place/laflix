export type MediaType = 'movie' | 'series' | 'channel' | 'tv' | string;

export interface ExtraDef {
  name: string;
  isRequired?: boolean;
  options?: string[];
}

export interface CatalogDef {
  type: MediaType;
  id: string;
  name?: string;
  extra?: ExtraDef[];
  pageSize?: number;
}

export interface Manifest {
  id: string;
  version?: string;
  name: string;
  description?: string;
  logo?: string;
  background?: string;
  types: MediaType[];
  catalogs?: CatalogDef[];
  resources?: Array<string | { name: string; types?: string[]; idPrefixes?: string[] }>;
  idPrefixes?: string[];
  behaviorHints?: Record<string, unknown>;
}

export interface InstalledAddon {
  url: string;
  manifest: Manifest;
  enabled: boolean;
  installedAt: number;
}

export interface Video {
  id: string;
  title?: string;
  season?: number;
  episode?: number;
  number?: number;
  released?: string;
  thumbnail?: string;
  overview?: string;
}

export interface MetaItem {
  id: string;
  type: MediaType;
  name: string;
  poster?: string;
  posterShape?: 'poster' | 'square' | 'landscape';
  background?: string;
  logo?: string;
  description?: string;
  releaseInfo?: string;
  released?: string;
  imdbRating?: string;
  runtime?: string;
  genres?: string[];
  cast?: string[];
  director?: string | string[];
  writer?: string | string[];
  country?: string;
  awards?: string;
  website?: string;
  videos?: Video[];
  behaviorHints?: { defaultVideoId?: string; hasScheduledVideos?: boolean; [k: string]: unknown };
}

export interface Stream {
  name?: string;
  title?: string;
  description?: string;
  infoHash?: string;
  fileIdx?: number;
  url?: string;
  ytId?: string;
  externalUrl?: string;
  behaviorHints?: {
    bingeGroup?: string;
    notWebReady?: boolean;
    proxyHeaders?: Record<string, Record<string, string>>;
    videoSize?: number;
    filename?: string;
    [k: string]: unknown;
  };
  addonName?: string;
  addonId?: string;
}

export interface Subtitle {
  id: string;
  url: string;
  lang: string;
  addonName?: string;
}

export interface ParsedStream {
  kind: 'direct' | 'external' | 'torrent' | 'yt';
  quality?: string;
  seeders?: number;
  size?: string;
  sizeBytes: number;
  tracker?: string;
  provider?: string;
  languages: string[];
  fileName?: string;
}

export interface LibraryEntry {
  key: string;
  meta: MetaItem;
  addedAt: number;
}

export interface ProgressEntry {
  key: string;
  meta: MetaItem;
  episode?: { season?: number; episode?: number; title?: string; id?: string };
  position: number;
  duration: number;
  updatedAt: number;
  sourceName?: string;
}

export interface HistoryEntry {
  key: string;
  meta: MetaItem;
  episode?: { season?: number; episode?: number; title?: string; id?: string };
  watchedAt: number;
  position: number;
  duration: number;
}

export interface Settings {
  skipBack: number;
  skipForward: number;
  longSkip: number;
  autoplayNext: boolean;
  posterSize: 'sm' | 'md' | 'lg';
  recentSearches: string[];
  onboardingDone: boolean;
}

export interface CatalogSource {
  addon: InstalledAddon;
  catalog: CatalogDef;
}

export interface CatalogResult {
  metas: MetaItem[];
  hasMore: boolean;
}

export interface PlayingPayload {
  meta: MetaItem;
  episode?: { season?: number; episode?: number; title?: string; id?: string };
  stream: Stream;
  addonName: string;
  parsed: ParsedStream;
}
