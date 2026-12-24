/**
 * Typed mirror of the LAFLIX Rust core models (camelCase JSON contract).
 * Source of truth: crates/laflix-core/src/models/*.rs
 */

export type MediaType = 'movie' | 'series' | 'anime' | 'channel' | 'tv' | 'other';

export interface ProgressSummary {
  positionSeconds: number;
  durationSeconds: number;
  percentage: number;
  episodeId: string | null;
  season: number | null;
  episode: number | null;
  updatedAt: string;
}

export interface MediaSummary {
  id: string;
  type: MediaType;
  name: string;
  poster: string | null;
  background: string | null;
  logo: string | null;
  year: string | null;
  releaseInfo: string | null;
  imdbRating: number | null;
  genres: string[];
  description: string | null;
  runtime: string | null;
  addonId: string | null;
  catalogId: string | null;
  inWatchlist: boolean;
  isFavorite: boolean;
  watched: boolean;
  progress: ProgressSummary | null;
}

export interface Video {
  id: string;
  title: string;
  season: number | null;
  episode: number | null;
  released: string | null;
  overview: string | null;
  thumbnail: string | null;
  rating: number | null;
}

export interface MetaDetail extends MediaSummary {
  cast: string[];
  director: string[];
  writer: string[];
  country: string | null;
  awards: string | null;
  website: string | null;
  videos: Video[];
  similar: MediaSummary[];
  trailerYoutubeIds: string[];
  sources: string[];
}

export interface CatalogDef {
  addonId: string;
  addonName: string;
  type: string;
  id: string;
  name: string;
  extraSupported: string[];
  genres: string[];
}

export interface CatalogPage {
  addonId: string;
  catalogId: string;
  mediaType: MediaType;
  name: string;
  items: MediaSummary[];
  hasMore: boolean;
  skip: number;
}

export type SectionLayout = 'poster' | 'wide' | 'continue';

export interface CatalogSection {
  id: string;
  title: string;
  layout: SectionLayout;
  items: MediaSummary[];
  catalog: { addonId: string; type: string; id: string; name: string; genre?: string | null } | null;
  total: number | null;
}

export interface SystemStatus {
  addonsInstalled: number;
  addonsEnabled: number;
  catalogCapableAddons: number;
  streamCapableAddons: number;
  mpvAvailable: boolean;
  mpvPath: string | null;
  torrentEngineAvailable: boolean;
  defaultDownloadDir: string;
}

export interface HomeResponse {
  hero: MediaSummary[];
  sections: CatalogSection[];
  status: SystemStatus;
  warnings: string[];
}

export interface HomeConfig {
  hero: CatalogRef[];
  rows: HomeRowConfig[];
}

export interface CatalogRef {
  addonId: string | null;
  type: string;
  id: string;
}

export interface HomeRowConfig {
  key: string;
  title: string;
  layout: SectionLayout;
  source:
    | { kind: 'catalog'; addonId: string | null; type: string; id: string }
    | { kind: 'genre'; addonId: string | null; type: string; catalogId: string; genre: string }
    | { kind: 'continueWatching' }
    | { kind: 'watchlist' }
    | { kind: 'recentlyWatched' };
  enabled: boolean;
}

export interface SearchResponse {
  query: string;
  results: MediaSummary[];
  sections: CatalogSection[];
  suggestions: string[];
  total: number;
  warnings: string[];
}

export interface SearchHistoryEntry {
  query: string;
  searchedAt: string;
}

/* ------------------------------------------------------------------ streams */

export type SourceType =
  | 'torrent'
  | 'magnet'
  | 'http'
  | 'hls'
  | 'dash'
  | 'local'
  | 'personalMedia'
  | 'external'
  | 'unknown';

export type SourceAvailability = 'available' | 'unavailable' | 'unverified';
export type PlaybackCompatibility = 'supported' | 'unavailable' | 'unknown';

export interface SubtitleRef {
  id: string;
  url: string;
  lang: string;
  label: string | null;
  format: string | null;
}

export interface StreamBehaviorHints {
  filename: string | null;
  bingeGroup: string | null;
  videoSize: number | null;
  videoHash: string | null;
}

export interface StreamCandidate {
  id: string;
  providerId: string;
  providerName: string;
  addonId: string | null;
  title: string;
  description: string | null;
  sourceType: SourceType;
  url: string | null;
  infoHash: string | null;
  quality: string | null;
  resolution: string | null;
  videoCodec: string | null;
  audioCodec: string | null;
  language: string | null;
  sizeBytes: number | null;
  sizeText: string | null;
  seeders: number | null;
  subtitles: SubtitleRef[];
  availability: SourceAvailability;
  compatibility: PlaybackCompatibility;
  compatibilityNote: string | null;
  score: number;
  behaviorHints: StreamBehaviorHints;
}

export interface StreamsResponse {
  media: MediaSummary;
  episode: Video | null;
  sources: StreamCandidate[];
  providersQueried: string[];
  warnings: string[];
}

export interface SubtitleTrack {
  id: string;
  addonId: string | null;
  addonName: string | null;
  url: string;
  lang: string;
  label: string;
  format: string;
}

/* ------------------------------------------------------------------- player */

export type PlayerStatus = 'idle' | 'loading' | 'playing' | 'paused' | 'ended' | 'error';
export type TrackKind = 'video' | 'audio' | 'subtitle';

export interface MediaTrack {
  id: string;
  kind: TrackKind;
  title: string | null;
  lang: string | null;
  codec: string | null;
  selected: boolean;
  external: boolean;
  default: boolean;
}

export interface NextEpisodeRef {
  videoId: string;
  season: number | null;
  episode: number | null;
  title: string;
}

export interface PlaybackSessionInfo {
  sessionId: string;
  mediaId: string;
  mediaType: string;
  title: string;
  poster: string | null;
  background: string | null;
  episodeId: string | null;
  season: number | null;
  episode: number | null;
  episodeTitle: string | null;
  providerId: string;
  providerName: string;
  sourceType: SourceType;
  sourceTitle: string;
  quality: string | null;
  behaviorHints: StreamBehaviorHints;
  engine: string;
  streamUrl: string | null;
  startedAt: string;
  resumedFrom: number | null;
  nextEpisode: NextEpisodeRef | null;
}

export interface PlayerState {
  engineAvailable: boolean;
  engineName: string;
  enginePath: string | null;
  engineVersion: string | null;
  status: PlayerStatus;
  session: PlaybackSessionInfo | null;
  paused: boolean;
  positionSeconds: number;
  durationSeconds: number;
  volume: number;
  muted: boolean;
  speed: number;
  fullscreen: boolean;
  videoWidth: number | null;
  videoHeight: number | null;
  droppedFrames: number | null;
  cacheSeconds: number | null;
  tracks: MediaTrack[];
  aspectRatio: string | null;
  error: string | null;
  updatedAt: string | null;
}

export type PlayerCommand =
  | { action: 'play' }
  | { action: 'pause' }
  | { action: 'togglePause' }
  | { action: 'seek'; positionSeconds: number }
  | { action: 'seekBy'; deltaSeconds: number }
  | { action: 'setVolume'; volume: number }
  | { action: 'setMute'; muted: boolean }
  | { action: 'setSpeed'; speed: number }
  | { action: 'setFullscreen'; fullscreen: boolean }
  | { action: 'setAudioTrack'; id: string }
  | { action: 'setSubtitleTrack'; id: string }
  | { action: 'addSubtitle'; url: string; lang?: string | null; title?: string | null }
  | { action: 'setAspectRatio'; ratio: string }
  | { action: 'stop' };

export interface PlayRequest {
  source: StreamCandidate;
  mediaId: string;
  type: string;
  title: string;
  poster?: string | null;
  background?: string | null;
  episodeId?: string | null;
  season?: number | null;
  episode?: number | null;
  episodeTitle?: string | null;
  startPositionSeconds?: number | null;
  nextEpisode?: NextEpisodeRef | null;
}

export interface TorrentStatus {
  id: string;
  infoHash: string;
  name: string | null;
  state: 'fetchingMetadata' | 'downloading' | 'completed' | 'stopped' | 'error';
  files: { index: number; name: string; length: number; isMedia: boolean; selected: boolean }[];
  selectedFile: { index: number; name: string; length: number; isMedia: boolean; selected: boolean } | null;
  totalBytes: number;
  downloadedBytes: number;
  progress: number;
  downloadSpeedBps: number;
  uploadSpeedBps: number;
  peers: number | null;
  streamUrl: string | null;
  error: string | null;
}

/* ------------------------------------------------------------------ library */

export interface PlaybackProgress {
  mediaId: string;
  mediaType: string;
  title: string;
  poster: string | null;
  year: string | null;
  addonId: string | null;
  episodeId: string | null;
  season: number | null;
  episode: number | null;
  episodeTitle: string | null;
  positionSeconds: number;
  durationSeconds: number;
  completed: boolean;
  updatedAt: string;
}

export interface WatchHistoryEntry {
  id: number;
  mediaId: string;
  mediaType: string;
  title: string;
  poster: string | null;
  episodeId: string | null;
  season: number | null;
  episode: number | null;
  episodeTitle: string | null;
  watchedAt: string;
  durationSeconds: number | null;
  completed: boolean;
}

export interface LibraryResponse {
  items: MediaSummary[];
  total: number;
}

export interface Collection {
  id: string;
  name: string;
  description: string | null;
  createdAt: string;
  updatedAt: string;
  items: MediaSummary[];
}

export interface MediaRefRequest {
  mediaId: string;
  type: string;
  name?: string | null;
  poster?: string | null;
  year?: string | null;
  addonId?: string | null;
}

export interface CreateCollectionRequest {
  name: string;
  description?: string | null;
}

export interface UpdateCollectionRequest {
  name?: string | null;
  description?: string | null;
}

export interface CollectionItemRequest {
  mediaId: string;
  type: string;
  name?: string | null;
  poster?: string | null;
  year?: string | null;
  addonId?: string | null;
}

export interface ProgressUpdateRequest {
  mediaId: string;
  type: string;
  title?: string | null;
  poster?: string | null;
  year?: string | null;
  addonId?: string | null;
  episodeId?: string | null;
  season?: number | null;
  episode?: number | null;
  episodeTitle?: string | null;
  positionSeconds: number;
  durationSeconds: number;
  completed?: boolean | null;
}

/* ------------------------------------------------------------------- addons */

export interface ManifestResourceObject {
  name: string;
  types?: string[];
  idPrefixes?: string[];
}

export type ManifestResource = string | ManifestResourceObject;

export interface ManifestCatalog {
  type: string;
  id: string;
  name?: string | null;
  genres?: string[] | null;
  extra?: (string | { name: string; options?: string[] | null; isRequired?: boolean | null })[];
  extraSupported?: string[];
  extraRequired?: string[];
}

export interface ManifestConfigField {
  key: string;
  type: string;
  title?: string | null;
  default?: unknown;
  options?: string[];
  required?: boolean | null;
}

export interface AddonManifest {
  id: string;
  version: string;
  name: string;
  description: string | null;
  logo: string | null;
  background: string | null;
  resources: ManifestResource[];
  types: string[];
  catalogs: ManifestCatalog[];
  idPrefixes: string[];
  addonCatalogs: ManifestCatalog[];
  behaviorHints: { adult?: boolean | null; p2p?: boolean | null; configurable?: boolean | null; configurationRequired?: boolean | null };
  config: unknown;
  contactEmail: string | null;
}

export type AddonStatus = 'connected' | 'degraded' | 'unreachable' | 'disabled';

export interface AddonPermissions {
  network: boolean;
  allowedResources: string[];
}

export interface InstalledAddon {
  id: string;
  name: string;
  version: string;
  description: string | null;
  logo: string | null;
  background: string | null;
  url: string;
  manifestUrl: string;
  manifest: AddonManifest;
  enabled: boolean;
  status: AddonStatus;
  lastError: string | null;
  lastCheckedAt: string | null;
  installedAt: string;
  permissions: AddonPermissions;
  config: Record<string, unknown>;
  configuredUrl: string | null;
}

export interface AddonHealth {
  addonId: string;
  healthy: boolean;
  status: AddonStatus;
  manifestVersion: string | null;
  installedVersion: string;
  updateAvailable: boolean;
  latencyMs: number | null;
  error: string | null;
  checkedAt: string;
}

export interface RegistryAddon {
  id: string;
  name: string;
  version: string;
  description: string | null;
  logo: string | null;
  manifestUrl: string;
  resources: string[];
  types: string[];
  catalogs: string[];
  installed: boolean;
  installedEnabled: boolean | null;
  source: string;
  reachable: boolean;
  error: string | null;
}

export interface AddonConfigUpdate {
  enabled?: boolean | null;
  permissions?: AddonPermissions | null;
  config?: Record<string, unknown> | null;
}

/* ------------------------------------------------------------------ providers */

export type ProviderKind = 'directUrl' | 'localLibrary';

export interface ProviderRecord {
  id: string;
  kind: ProviderKind;
  name: string;
  config: Record<string, unknown>;
  enabled: boolean;
  priority: number;
  createdAt: string;
}

export interface ProviderUpsert {
  kind: ProviderKind;
  name: string;
  config: Record<string, unknown>;
  enabled?: boolean;
  priority?: number;
}

/* ------------------------------------------------------------------- settings */

export interface Settings {
  general: {
    language: string;
    defaultPage: string;
    startupBehavior: string;
    resumeLastSession: boolean;
  };
  playback: {
    preferredQuality: string;
    preferredAudioLanguage: string;
    subtitleLanguage: string;
    playerEngine: string;
    resumeBehavior: 'ask' | 'always' | 'never' | string;
    autoPlayNext: boolean;
    subtitleScale: number;
    completedThreshold: number;
    /** Seconds skipped by ArrowLeft/ArrowRight and the skip buttons. */
    skipSeconds?: number;
    /** Seconds skipped by Shift+ArrowLeft/Shift+ArrowRight. */
    skipLongSeconds?: number;
  };
  streaming: {
    autoSelectSource: boolean;
    maxQuality: string;
    preferredLanguages: string[];
    sourcePreferences: SourceType[];
    torrentDownloadDir: string;
    torrentMaxDownloadKbps: number | null;
    torrentMaxUploadKbps: number;
    torrentListenPort: number | null;
    torrentStopAfterPlayback: boolean;
    torrentPieceDeadlineMs: number;
    addonTimeoutSeconds: number;
  };
  addons: {
    autoCheckUpdates: boolean;
    healthCheckIntervalMinutes: number;
    allowLocalNetworkAddons: boolean;
  };
  appearance: {
    theme: string;
    accentColor: string;
    posterSize: string;
    reduceMotion: boolean;
    tvMode: string;
    showTitlesOnCards: boolean;
    backdropQuality: string;
  };
  privacy: {
    saveWatchHistory: boolean;
    saveSearchHistory: boolean;
    recentlyWatchedOnHome: boolean;
    analyticsEnabled: boolean;
  };
}

/* ------------------------------------------------------------ system/storage */

export interface StorageReport {
  dataDir: string;
  cacheDir: string;
  downloadDir: string;
  databaseBytes: number;
  cacheBytes: number;
  downloadsBytes: number;
  subtitleCacheBytes: number;
  metadataCacheEntries: number;
  metadataCacheBytes: number;
}

export interface BootstrapResponse {
  appName: string;
  version: string;
  apiVersion: string;
  status: SystemStatus;
  engine: {
    mpvAvailable: boolean;
    mpvPath: string | null;
    mpvVersion: string | null;
    torrentAvailable: boolean;
    uploadEnabled: false;
    ffmpegAvailable: boolean;
    ffmpegPath: string | null;
    ffmpegVersion: string | null;
  };
  paths: { dataDir: string; cacheDir: string; downloadDir: string };
}

/* --------------------------------------------------------- embedded player */

export interface WebAudioTrack {
  index: number;
  title: string | null;
  language: string | null;
  codec: string | null;
  channels: number | null;
  selected: boolean;
}

export interface WebPlayerSession {
  sessionId: string;
  mode: 'direct' | 'hls';
  status: 'preparing' | 'ready' | 'error' | string;
  streamUrl: string;
  startOffsetSeconds: number;
  durationSeconds: number;
  audioTracks: WebAudioTrack[];
  mediaId: string;
  mediaType: string;
  title: string;
  poster: string | null;
  background: string | null;
  episodeId: string | null;
  season: number | null;
  episode: number | null;
  episodeTitle: string | null;
  providerId: string;
  providerName: string;
  sourceType: SourceType;
  sourceTitle: string;
  quality: string | null;
  seeders: number | null;
  behaviorHints: StreamBehaviorHints;
  nextEpisode: NextEpisodeRef | null;
  resumedFrom: number | null;
  error: string | null;
  startedAt: string;
  epoch: number;
  ffmpegUsed: boolean;
  /** Multiplier baked into the stream timeline by FFmpeg (1 for normal playback). */
  streamSpeed?: number;
  torrentId: string | null;
}

export type WebPlayerCommand =
  | { action: 'seek'; positionSeconds: number }
  | { action: 'setAudio'; index: number; positionSeconds?: number }
  | { action: 'setSpeed'; speed: number; positionSeconds?: number }
  | { action: 'cancelStart' }
  | { action: 'stop' };

export interface HistoryAddRequest {
  mediaId: string;
  type: string;
  title: string;
  poster?: string | null;
  episodeId?: string | null;
  season?: number | null;
  episode?: number | null;
  episodeTitle?: string | null;
  durationSeconds?: number | null;
  completed?: boolean;
}

export interface BackupHistoryRow {
  mediaId: string;
  type: string;
  title: string;
  poster?: string | null;
  episodeId?: string | null;
  season?: number | null;
  episode?: number | null;
  episodeTitle?: string | null;
  watchedAt: string;
  durationSeconds?: number | null;
  completed: boolean;
}

export interface BackupPayload {
  version: number;
  exportedAt: string;
  watchlist: MediaRefRequest[];
  favorites: MediaRefRequest[];
  progress: Array<{
    mediaId: string;
    type: string;
    title: string;
    poster?: string | null;
    year?: string | null;
    episodeId?: string | null;
    season?: number | null;
    episode?: number | null;
    episodeTitle?: string | null;
    positionSeconds: number;
    durationSeconds: number;
    completed: boolean;
  }>;
  collections: Array<{ name: string; description?: string | null; items: MediaRefRequest[] }>;
  watchHistory: BackupHistoryRow[];
  searchHistory: SearchHistoryEntry[];
  addons: InstalledAddon[];
  providers: ProviderRecord[];
  settings: Settings | null;
}

export interface ImportSummary {
  watchlist: number;
  favorites: number;
  progress: number;
  collections: number;
  watchHistory: number;
  searchHistory: number;
  addons: number;
  providers: number;
  settingsApplied?: boolean;
}

export interface SubtitleConvertResult {
  vtt: string;
  cues: number;
}

export interface SubtitleSyncResult {
  /** Add to every cue time; positive shows subtitles later. */
  offsetSeconds: number;
  /** Normalised correlation peak (-1..1). */
  confidence: number;
  /** Lead over the best far-away alternative peak. */
  margin: number;
  /** Only apply offsetSeconds automatically when true. */
  confident: boolean;
  analyzedSeconds: number;
  windowStartSeconds: number;
}
