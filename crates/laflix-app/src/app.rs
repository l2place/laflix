use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering as AtomicOrdering;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use eframe::egui::{self, ColorImage, Context, Pos2, Rect, TextureHandle, TextureOptions};
use laflix_core::models::{
    InstalledAddon, LibraryEntry, MetaDetail, MetaPreview, ProgressEntry, Stream, Subtitle,
    TorrentOptions, TorrentStreamRequest, Video,
};
use laflix_core::{
    clamp_playback_speed, parse_imported_profile, read_json_file, write_json_file, AppConfig,
    AppPaths, ImportedProfile, LaflixBackup, LibraryConfig, Settings, MAX_SUBTITLE_OFFSET_MS,
};
use laflix_database::Database;
use laflix_player::{NativePlayer, PlaybackState, SubtitleCue};
use laflix_security::HttpClient;
use laflix_torrent::TorrentEngine;
use tokio::runtime::Runtime;
use tokio::sync::Semaphore;

use crate::theme;

const IMAGE_LIMIT: usize = 12 * 1024 * 1024;
const IMAGE_CONCURRENCY: usize = 16;
const IMAGE_CACHE_MAGIC: &[u8; 4] = b"LFX1";
const IMAGE_CACHE_MAX_SIDE: usize = 2048;
const POSTER_MAX_DIM: u32 = 480;
const BACKDROP_MAX_DIM: u32 = 1440;
pub(crate) const ROW_PREFETCH_POSTERS: usize = 24;
const HOME_ROWS_PER_ADDON: usize = 4;
const HOME_ROWS_TOTAL: usize = 12;
const HOVER_DELAY: f64 = 0.38;
const ANIME_ADDON_ID: &str = "community.anime.kitsu";
const PROGRESS_SAVE_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub enum LoadState<T> {
    Loading,
    Ready(T),
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Discover,
    Categories,
    Search,
    Library,
    Addons,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryTab {
    Continue,
    Watchlist,
    Watched,
    Favorite,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchKind {
    All,
    Movie,
    Series,
    Anime,
    Other,
}

impl SearchKind {
    pub const ALL: [SearchKind; 5] = [
        SearchKind::All,
        SearchKind::Movie,
        SearchKind::Series,
        SearchKind::Anime,
        SearchKind::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SearchKind::All => "All",
            SearchKind::Movie => "Movies",
            SearchKind::Series => "Series",
            SearchKind::Anime => "Anime",
            SearchKind::Other => "Other",
        }
    }

    pub fn matches(self, item: &MetaPreview) -> bool {
        let anime = item.media_type == "anime" || item.id.starts_with("kitsu:");
        match self {
            SearchKind::All => true,
            SearchKind::Movie => item.media_type == "movie",
            SearchKind::Series => item.media_type == "series" && !anime,
            SearchKind::Anime => anime,
            SearchKind::Other => {
                !matches!(item.media_type.as_str(), "movie" | "series" | "anime") && !anime
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamFilter {
    All,
    Playable,
    Torrent,
    External,
}

impl StreamFilter {
    pub const ALL: [StreamFilter; 4] = [
        StreamFilter::All,
        StreamFilter::Playable,
        StreamFilter::Torrent,
        StreamFilter::External,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StreamFilter::All => "All",
            StreamFilter::Playable => "Playable",
            StreamFilter::Torrent => "Torrent",
            StreamFilter::External => "External",
        }
    }

    pub fn matches(self, stream: &Stream) -> bool {
        match self {
            StreamFilter::All => true,
            StreamFilter::Playable => stream.url.is_some(),
            StreamFilter::Torrent => stream.info_hash.is_some(),
            StreamFilter::External => {
                stream.url.is_none() && stream.info_hash.is_none() && stream.external_url.is_some()
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamSort {
    Default,
    Seeders,
    Size,
    Quality,
}

impl StreamSort {
    pub const ALL: [StreamSort; 4] = [
        StreamSort::Default,
        StreamSort::Seeders,
        StreamSort::Size,
        StreamSort::Quality,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StreamSort::Default => "Default",
            StreamSort::Seeders => "Seeders",
            StreamSort::Size => "Size",
            StreamSort::Quality => "Quality",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserFilter {
    All,
    Catalogs,
    Streams,
    Subtitles,
}

impl BrowserFilter {
    pub const ALL: [BrowserFilter; 4] = [
        BrowserFilter::All,
        BrowserFilter::Catalogs,
        BrowserFilter::Streams,
        BrowserFilter::Subtitles,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BrowserFilter::All => "All",
            BrowserFilter::Catalogs => "Catalogs",
            BrowserFilter::Streams => "Streams",
            BrowserFilter::Subtitles => "Subtitles",
        }
    }

    pub fn matches(self, manifest: &laflix_core::models::Manifest) -> bool {
        match self {
            BrowserFilter::All => true,
            BrowserFilter::Catalogs => manifest.supports_resource_any("catalog"),
            BrowserFilter::Streams => manifest.supports_resource_any("stream"),
            BrowserFilter::Subtitles => manifest.supports_resource_any("subtitles"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AnnotatedSubtitle {
    pub addon_name: String,
    pub subtitle: Subtitle,
}

#[derive(Debug, Clone)]
pub struct NextEpisode {
    pub id: String,
    pub label: String,
    pub title: String,
}

#[derive(Debug, Clone, Copy)]
pub enum ImageKind {
    Poster,
    Backdrop,
}

#[derive(Debug, Clone)]
pub struct HomeRow {
    pub key: String,
    pub addon_id: String,
    pub media_type: String,
    pub catalog_id: String,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct CatalogOption {
    pub key: String,
    pub addon_id: String,
    pub addon_name: String,
    pub media_type: String,
    pub catalog_id: String,
    pub label: String,
    pub type_label: String,
    /// Options for the catalog's `genre` extra (typically genres, or years for "New").
    pub genres: Vec<String>,
    pub genre_required: bool,
    pub searchable: bool,
    pub paginated: bool,
    /// True when every required extra can be supplied by the category filters.
    pub supported: bool,
}

impl CatalogOption {
    pub fn default_genre(&self) -> String {
        if self.genre_required {
            self.genres.first().cloned().unwrap_or_default()
        } else {
            String::new()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CategorySort {
    #[default]
    Default,
    Rating,
    Year,
    Name,
}

impl CategorySort {
    pub const ALL: [CategorySort; 4] = [
        CategorySort::Default,
        CategorySort::Rating,
        CategorySort::Year,
        CategorySort::Name,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CategorySort::Default => "Featured",
            CategorySort::Rating => "Top rated",
            CategorySort::Year => "Newest",
            CategorySort::Name => "A–Z",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategoryMenu {
    Catalog,
    Genre,
    Sort,
}

#[derive(Debug)]
pub struct CategoryState {
    pub catalog: Option<String>,
    pub genre: String,
    pub query: String,
    pub query_dirty: bool,
    pub query_changed_at: f64,
    pub sort: CategorySort,
    pub items: Vec<MetaPreview>,
    pub loading: bool,
    pub loading_more: bool,
    pub error: Option<String>,
    pub exhausted: bool,
    pub next_skip: usize,
    pub request_id: u64,
    /// Master switch for the filter panel (Catalog / Genre / Sort).
    pub filters_hidden: bool,
    /// Dropdown currently expanded in the filter panel.
    pub open_menu: Option<CategoryMenu>,
}

impl Default for CategoryState {
    fn default() -> Self {
        Self {
            catalog: None,
            genre: String::new(),
            query: String::new(),
            query_dirty: false,
            query_changed_at: 0.0,
            sort: CategorySort::Default,
            items: Vec::new(),
            loading: false,
            loading_more: false,
            error: None,
            exhausted: false,
            next_skip: 0,
            request_id: 0,
            filters_hidden: false,
            open_menu: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AnnotatedStream {
    pub addon_name: String,
    pub stream: Stream,
}

#[derive(Debug)]
pub struct SearchState {
    pub query: String,
    pub dirty: bool,
    pub changed_at: f64,
    pub generation: u64,
    pub loading: bool,
    pub results: Vec<(String, MetaPreview)>,
    pub errors: usize,
    pub kind: SearchKind,
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            query: String::new(),
            dirty: false,
            changed_at: 0.0,
            generation: 0,
            loading: false,
            results: Vec::new(),
            errors: 0,
            kind: SearchKind::All,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DetailsState {
    pub media_type: String,
    pub id: String,
    pub preview: MetaPreview,
    pub nonce: u64,
    pub season: Option<u32>,
    pub episode_id: Option<String>,
    pub streams_open: bool,
    pub streams: HashMap<String, LoadState<Vec<AnnotatedStream>>>,
    pub opened_at: f64,
    pub scroll_to_sources: bool,
    pub stream_filter: StreamFilter,
    pub stream_sort: StreamSort,
    pub stream_show_all: bool,
}

#[derive(Debug, Clone)]
pub struct HoverSeed {
    pub card_id: String,
    pub since: f64,
}

#[derive(Debug, Clone)]
pub struct HoverPanel {
    pub card_id: String,
    pub item: MetaPreview,
    pub rect: Rect,
    pub anim: f32,
    pub closing: bool,
    pub exit_since: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct HoverSignal {
    pub card_id: String,
    pub item: MetaPreview,
    pub rect: Rect,
}

#[derive(Debug, Clone)]
pub struct RowScroll {
    pub offset: f32,
    pub target: f32,
}

pub struct Toast {
    pub message: String,
    pub at: f64,
}

pub struct PlayerSession {
    pub player: NativePlayer,
    pub texture: Option<TextureHandle>,
    pub url: String,
    pub media_type: String,
    pub media_id: String,
    pub title: String,
    pub poster: Option<String>,
    pub addon_name: String,
    pub last_save: Instant,
    pub last_activity: f64,
    pub scrub: Option<f64>,
    pub seek_hover: Option<f64>,
    pub volume: f32,
    pub muted: bool,
    pub last_volume: f32,
    pub speed: f64,
    pub fullscreen: bool,
    pub ever_played: bool,
    pub start_error: Option<String>,
    pub stats_until: Option<f64>,
    pub speed_menu_open: bool,
    pub subtitle_menu_open: bool,
    pub seeders: Option<u32>,
    pub file_size: Option<String>,
    pub subtitle_tracks: Vec<AnnotatedSubtitle>,
    pub subtitles_loading: bool,
    pub subtitles_loaded: bool,
    pub subtitles_error: Option<String>,
    pub subtitle_active: Option<usize>,
    pub subtitle_cues: Vec<SubtitleCue>,
    pub subtitle_loading_url: Option<String>,
    pub subtitle_offset_ms: i32,
    pub auto_sync_busy: bool,
    pub auto_sync_status: Option<String>,
    pub series_id: Option<String>,
    pub series_name: Option<String>,
    pub episode_id: Option<String>,
    pub next_episode: Option<NextEpisode>,
    pub auto_next_at: Option<f64>,
    pub auto_next_loading: bool,
    pub marked_watched: bool,
}

#[derive(Debug, Clone)]
pub struct PlaybackTarget {
    pub url: String,
    pub title: String,
    pub media_type: String,
    pub media_id: String,
    pub poster: Option<String>,
    pub addon_name: String,
    pub seeders: Option<u32>,
    pub file_size: Option<String>,
    pub series_id: Option<String>,
    pub series_name: Option<String>,
    pub episode_id: Option<String>,
    /// Set for torrent-only sources (Torrentio infoHash); `url` stays empty
    /// until the torrent engine resolves a localhost bridge URL.
    pub torrent_hash: Option<String>,
    pub torrent_file_index: Option<u32>,
}

/// Lazily-created BitTorrent streaming engine (DHT/tracker metadata, sequential
/// piece priority, localhost range bridge). Shared across playback tasks.
pub struct TorrentRuntime {
    download_dir: PathBuf,
    engine: tokio::sync::Mutex<Option<Arc<TorrentEngine>>>,
}

impl TorrentRuntime {
    fn new(download_dir: PathBuf) -> Self {
        Self {
            download_dir,
            engine: tokio::sync::Mutex::new(None),
        }
    }

    async fn engine(&self) -> std::result::Result<Arc<TorrentEngine>, String> {
        let mut guard = self.engine.lock().await;
        if let Some(engine) = guard.as_ref() {
            return Ok(engine.clone());
        }
        let engine = TorrentEngine::new(self.download_dir.clone())
            .await
            .map_err(|err| err.to_string())?;
        let engine = Arc::new(engine);
        *guard = Some(engine.clone());
        Ok(engine)
    }

    async fn current(&self) -> Option<Arc<TorrentEngine>> {
        self.engine.lock().await.clone()
    }
}

pub struct TorrentPending {
    pub request_id: u64,
    pub title: String,
    pub target: PlaybackTarget,
}

pub enum AppMsg {
    AddonInstalled(Result<InstalledAddon, String>),
    Catalog {
        key: String,
        result: Result<Vec<MetaPreview>, String>,
    },
    CategoryPage {
        request_id: u64,
        append: bool,
        result: Result<Vec<MetaPreview>, String>,
    },
    Meta {
        key: String,
        result: Result<MetaDetail, String>,
    },
    Streams {
        target: String,
        result: Result<Vec<AnnotatedStream>, String>,
    },
    Image {
        url: String,
        result: Result<ColorImage, String>,
    },
    Search {
        generation: u64,
        results: Vec<(String, MetaPreview)>,
        errors: usize,
    },
    Library {
        entries: Vec<LibraryEntry>,
        history: Vec<LibraryEntry>,
        progress: Vec<ProgressEntry>,
    },
    AddonBrowser(Result<Vec<InstalledAddon>, String>),
    Subtitles {
        media_type: String,
        media_id: String,
        result: Result<Vec<AnnotatedSubtitle>, String>,
    },
    SubtitleFile {
        media_type: String,
        media_id: String,
        index: usize,
        url: String,
        result: Result<Vec<u8>, String>,
    },
    AutoSync {
        media_type: String,
        media_id: String,
        result: Option<i32>,
    },
    NextEpisodeReady {
        media_type: String,
        media_id: String,
        result: Result<PlaybackTarget, String>,
    },
    TorrentReady {
        request_id: u64,
        url: String,
    },
    TorrentFailed {
        request_id: u64,
        error: String,
    },
}

pub struct LaflixApp {
    pub rt: Runtime,
    pub paths: AppPaths,
    pub db: Database,
    pub http: HttpClient,
    pub tx: Sender<AppMsg>,
    pub rx: Receiver<AppMsg>,
    pub image_semaphore: Arc<Semaphore>,

    pub version: &'static str,
    pub settings: Settings,
    pub saved_settings: Settings,
    pub prefs: AppConfig,
    pub addons: Vec<InstalledAddon>,
    pub watchlist: Vec<LibraryEntry>,
    pub favorites: Vec<LibraryEntry>,
    pub watched: Vec<LibraryEntry>,
    pub history: Vec<LibraryEntry>,
    pub progress: Vec<ProgressEntry>,

    pub browser_addons: Vec<InstalledAddon>,
    pub browser_loading: bool,
    pub browser_error: Option<String>,
    pub browser_query: String,
    pub browser_filter: BrowserFilter,
    pub browser_page: usize,
    pub reset_confirm: bool,

    pub page: Page,
    pub page_changed_at: f64,
    pub page_nonce: u64,
    pub library_tab: LibraryTab,
    pub onboarding_busy: bool,
    pub onboarding_error: Option<String>,
    pub custom_addon_url: String,
    pub install_busy: Option<String>,
    pub addon_error: Option<String>,
    pub show_installed_in_registry: HashSet<String>,

    pub home_rows: Vec<HomeRow>,
    pub catalogs: HashMap<String, LoadState<Vec<MetaPreview>>>,
    pub hero_items: Vec<MetaPreview>,
    pub hero_index: usize,
    pub hero_prev_index: Option<usize>,
    pub hero_changed_at: f64,
    pub hero_hovered: bool,
    pub row_scroll: HashMap<String, RowScroll>,

    pub discover_options: Vec<CatalogOption>,
    pub discover_selected: usize,
    pub discover_items: HashMap<String, LoadState<Vec<MetaPreview>>>,

    pub categories: CategoryState,
    pub categories_type: String,

    pub search: SearchState,
    /// Expanding search bar in the top nav (between My List and Add-ons).
    pub nav_search_open: bool,
    pub nav_search_focus: bool,

    pub metas: HashMap<String, LoadState<MetaDetail>>,
    pub details: Option<DetailsState>,
    /// Monotonic counter for details modal layer ids. Reusing ids lets egui's
    /// area z-order from a previous open (e.g. backdrop raised to top by an
    /// outside click) persist into the next open and draw the backdrop over
    /// the panel, dimming the whole modal.
    details_nonce: u64,
    /// Native window handle, used by the custom borderless-window controls.
    pub(crate) window_hwnd: isize,

    pub hover_seed: Option<HoverSeed>,
    pub hover_panel: Option<HoverPanel>,
    pub hover_panel_rect: Option<Rect>,
    pub hover_in_panel: bool,
    /// Hover preview stays suppressed until this instant after a wheel scroll,
    /// so the floating card never steals scrolling or pops back mid-momentum.
    pub hover_scroll_suppress_until: f64,
    pub frame_hover_signal: Option<HoverSignal>,
    pub scroll_offset: f32,

    pub player: Option<PlayerSession>,
    pub torrent_runtime: Arc<TorrentRuntime>,
    pub torrent_pending: Option<TorrentPending>,
    torrent_seq: u64,
    active_torrent_hash: Option<String>,

    pub textures: HashMap<String, TextureHandle>,
    pub image_requested: HashSet<String>,
    pub image_failed: HashSet<String>,

    pub toast: Option<Toast>,
    pub dev_page: Option<String>,
    pub dev_open: Option<String>,
    pub dev_play: Option<String>,
    pub dev_applied: bool,
}

impl LaflixApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::center_window_on_primary_monitor(cc);
        theme::install(&cc.egui_ctx);

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .thread_name("laflix-bg")
            .build()
            .expect("create tokio runtime");

        let paths = AppPaths::resolve().unwrap_or_else(|_| {
            let fallback = std::env::temp_dir().join("LAFLIX");
            let _ = std::fs::create_dir_all(&fallback);
            AppPaths {
                db_path: fallback.join("laflix.db"),
                config_path: fallback.join("config.json"),
                library_path: fallback.join("library.json"),
                images_dir: fallback.join("cache").join("images"),
                logs_dir: fallback.join("logs"),
                downloads_dir: fallback.join("downloads"),
                cache_dir: fallback.join("cache"),
                data_dir: fallback,
            }
        });
        let _ = paths.ensure();

        let db = rt
            .block_on(Database::connect(&paths.db_path))
            .expect("open LAFLIX database");
        let mut settings = rt.block_on(db.load_settings()).unwrap_or_default();
        let mut prefs = match read_json_file::<AppConfig>(&paths.config_path) {
            Some(mut cfg) => {
                cfg.normalize();
                settings = cfg.settings.clone();
                cfg
            }
            None => AppConfig {
                settings: settings.clone(),
                ..Default::default()
            },
        };
        prefs.normalize();
        let _ = rt.block_on(db.save_settings(&settings));
        let addons = rt.block_on(db.list_addons()).unwrap_or_default();
        let entries = rt.block_on(db.library_list(None)).unwrap_or_default();
        let history = rt.block_on(db.history_list(120)).unwrap_or_default();
        let progress = rt.block_on(db.progress_list(100)).unwrap_or_default();
        let watched = rt.block_on(db.watched_list(200)).unwrap_or_default();

        let mut watchlist = Vec::new();
        let mut favorites = Vec::new();
        for entry in entries {
            match entry.kind.as_str() {
                "watchlist" => watchlist.push(entry),
                "favorite" => favorites.push(entry),
                _ => {}
            }
        }

        let installed_ids: HashSet<String> = addons
            .iter()
            .map(|addon| addon.manifest.id.clone())
            .collect();

        let (tx, rx) = mpsc::channel();
        let torrent_runtime = Arc::new(TorrentRuntime::new(paths.downloads_dir.join("torrents")));
        let mut app = Self {
            rt,
            paths,
            db,
            http: HttpClient::new(settings.allow_local_addons),
            tx,
            rx,
            image_semaphore: Arc::new(Semaphore::new(IMAGE_CONCURRENCY)),
            version: env!("CARGO_PKG_VERSION"),
            settings: settings.clone(),
            saved_settings: settings,
            prefs,
            addons,
            watchlist,
            favorites,
            watched,
            history,
            progress,
            browser_addons: Vec::new(),
            browser_loading: false,
            browser_error: None,
            browser_query: String::new(),
            browser_filter: BrowserFilter::All,
            browser_page: 0,
            reset_confirm: false,
            page: Page::Home,
            page_changed_at: 0.0,
            page_nonce: 0,
            library_tab: LibraryTab::Watchlist,
            onboarding_busy: false,
            onboarding_error: None,
            custom_addon_url: String::new(),
            install_busy: None,
            addon_error: None,
            show_installed_in_registry: installed_ids,
            home_rows: Vec::new(),
            catalogs: HashMap::new(),
            hero_items: Vec::new(),
            hero_index: 0,
            hero_prev_index: None,
            hero_changed_at: 0.0,
            hero_hovered: false,
            row_scroll: HashMap::new(),
            discover_options: Vec::new(),
            discover_selected: 0,
            discover_items: HashMap::new(),
            categories: CategoryState::default(),
            categories_type: "all".into(),
            search: SearchState::default(),
            nav_search_open: false,
            nav_search_focus: false,
            metas: HashMap::new(),
            details: None,
            details_nonce: 0,
            window_hwnd: crate::window_hwnd(cc),
            hover_seed: None,
            hover_panel: None,
            hover_panel_rect: None,
            hover_in_panel: false,
            hover_scroll_suppress_until: 0.0,
            frame_hover_signal: None,
            scroll_offset: 0.0,
            player: None,
            torrent_runtime,
            torrent_pending: None,
            torrent_seq: 0,
            active_torrent_hash: None,
            textures: HashMap::new(),
            image_requested: HashSet::new(),
            image_failed: HashSet::new(),
            toast: None,
            dev_page: if cfg!(debug_assertions) {
                std::env::var("LAFLIX_DEV_PAGE").ok()
            } else {
                None
            },
            dev_open: if cfg!(debug_assertions) {
                std::env::var("LAFLIX_DEV_OPEN").ok()
            } else {
                None
            },
            dev_play: if cfg!(debug_assertions) {
                std::env::var("LAFLIX_DEV_PLAY").ok()
            } else {
                None
            },
            dev_applied: false,
        };
        app.hydrate_profile_files(&cc.egui_ctx);
        app.load_addon_browser(&cc.egui_ctx);
        let cache_dir = app.paths.images_dir.clone();
        app.rt.spawn_blocking(move || {
            prune_image_cache(&cache_dir, 512 * 1024 * 1024);
        });
        app.rebuild_discovery();
        app.rebuild_home(&cc.egui_ctx);
        app.page_changed_at = Self::now(&cc.egui_ctx);
        app.hero_changed_at = app.page_changed_at;
        app.ensure_anime_addon(&cc.egui_ctx);
        app
    }

    pub fn now(ctx: &Context) -> f64 {
        ctx.input(|i| i.time)
    }

    pub fn show_toast(&mut self, ctx: &Context, message: impl Into<String>) {
        self.toast = Some(Toast {
            message: message.into(),
            at: Self::now(ctx),
        });
    }

    pub fn enabled_addons(&self) -> Vec<InstalledAddon> {
        self.addons
            .iter()
            .filter(|addon| addon.enabled)
            .cloned()
            .collect()
    }

    pub fn is_in_list(&self, kind: &str, item: &MetaPreview) -> bool {
        let list = match kind {
            "watchlist" => &self.watchlist,
            "favorite" => &self.favorites,
            "watched" => &self.watched,
            _ => return false,
        };
        list.iter()
            .any(|entry| entry.media_type == item.media_type && entry.media_id == item.id)
    }

    pub fn is_watched(&self, media_type: &str, media_id: &str) -> bool {
        self.watched
            .iter()
            .any(|entry| entry.media_type == media_type && entry.media_id == media_id)
    }

    // ---- profile files / persistence -----------------------------------

    pub fn persist_config(&mut self) {
        self.prefs.settings = self.settings.clone();
        self.prefs.normalize();
        let cfg = self.prefs.clone();
        let path = self.paths.config_path.clone();
        self.rt.spawn(async move {
            let _ = write_json_file(&path, &cfg);
        });
    }

    pub fn current_library_config(&self) -> LibraryConfig {
        LibraryConfig {
            watchlist: self.watchlist.clone(),
            favorites: self.favorites.clone(),
            watched: self.watched.clone(),
            progress: self.progress.clone(),
            history: self.history.clone(),
            addons: self.addons.clone(),
        }
    }

    pub fn current_app_config(&self) -> AppConfig {
        let mut config = self.prefs.clone();
        config.settings = self.settings.clone();
        config.normalize();
        config
    }

    pub fn persist_library(&self) {
        let config = self.current_library_config();
        let path = self.paths.library_path.clone();
        self.rt.spawn(async move {
            let _ = write_json_file(&path, &config);
        });
    }

    /// Open a native save dialog and export config.json + library.json as one backup.
    pub fn export_backup(&mut self, ctx: &Context) {
        let default_name = format!("laflix-backup-{}.json", Utc::now().format("%Y%m%d-%H%M%S"));
        let Some(mut path) = rfd::FileDialog::new()
            .set_title("Export LAFLIX backup")
            .add_filter("LAFLIX backup (JSON)", &["json"])
            .set_file_name(&default_name)
            .save_file()
        else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("json");
        }
        let backup = LaflixBackup::new(
            self.current_app_config(),
            self.current_library_config(),
            Utc::now().to_rfc3339(),
        );
        match write_json_file(&path, &backup) {
            Ok(()) => self.show_toast(ctx, format!("Exported backup to {}", path.display())),
            Err(err) => self.show_toast(ctx, format!("Export failed: {err}")),
        }
    }

    /// Open a native file dialog and import a combined backup or plain config/library JSON.
    pub fn import_backup(&mut self, ctx: &Context) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Import LAFLIX backup or config")
            .add_filter("LAFLIX backup or config (JSON)", &["json"])
            .pick_file()
        else {
            return;
        };
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) => {
                self.show_toast(ctx, format!("Import failed: could not read file ({err})"));
                return;
            }
        };
        match parse_imported_profile(&bytes) {
            Ok(ImportedProfile::Backup(backup)) => {
                self.restore_profile(ctx, backup.config, backup.library);
                self.show_toast(ctx, "Backup imported");
            }
            Ok(ImportedProfile::ConfigOnly(config)) => {
                let library = self.current_library_config();
                self.restore_profile(ctx, config, library);
                self.show_toast(ctx, "Config imported");
            }
            Ok(ImportedProfile::LibraryOnly(library)) => {
                let config = self.current_app_config();
                self.restore_profile(ctx, config, library);
                self.show_toast(ctx, "Library imported");
            }
            Err(err) => {
                self.show_toast(ctx, format!("Import failed: {err}"));
            }
        }
    }

    fn restore_profile(&mut self, ctx: &Context, mut config: AppConfig, library: LibraryConfig) {
        config.normalize();
        // Clamp imported collections to the same limits used by the live UI.
        let mut library = library;
        library.history.truncate(200);
        library.progress.truncate(100);

        self.settings = config.settings.clone();
        self.saved_settings = self.settings.clone();
        self.prefs = config.clone();
        self.http = HttpClient::new(self.settings.allow_local_addons);
        self.addons = library.addons.clone();
        self.show_installed_in_registry = library
            .addons
            .iter()
            .map(|addon| addon.manifest.id.clone())
            .collect();
        self.watchlist = library.watchlist.clone();
        self.favorites = library.favorites.clone();
        self.watched = library.watched.clone();
        self.progress = library.progress.clone();
        self.history = library.history.clone();

        let db = self.db.clone();
        let cfg_for_db = config.clone();
        let lib_for_db = library.clone();
        self.rt.spawn(async move {
            let _ = db.replace_profile(&cfg_for_db, &lib_for_db).await;
        });
        self.persist_config();
        self.persist_library();

        self.reset_confirm = false;
        self.details = None;
        self.clear_hover();
        self.metas.clear();
        self.catalogs.clear();
        self.discover_items.clear();
        self.categories = CategoryState::default();
        self.search = SearchState::default();
        self.hero_items.clear();
        self.hero_index = 0;
        self.hero_prev_index = None;
        self.row_scroll.clear();
        self.page_nonce = self.page_nonce.wrapping_add(1);
        self.rebuild_discovery();
        self.rebuild_home(ctx);
        ctx.request_repaint();
    }

    /// Factory reset: wipe add-ons, lists, watched, history, progress, settings and JSON files.
    pub fn reset_fresh_profile(&mut self, ctx: &Context) {
        self.settings = Settings::default();
        self.saved_settings = self.settings.clone();
        self.prefs = AppConfig::default();
        self.http = HttpClient::new(false);
        self.addons.clear();
        self.watchlist.clear();
        self.favorites.clear();
        self.watched.clear();
        self.history.clear();
        self.progress.clear();
        self.show_installed_in_registry.clear();
        self.browser_query.clear();
        self.browser_filter = BrowserFilter::All;
        self.browser_page = 0;
        self.reset_confirm = false;
        self.details = None;
        self.clear_hover();
        self.metas.clear();
        self.catalogs.clear();
        self.discover_items.clear();
        self.categories = CategoryState::default();
        self.categories_type = "all".into();
        self.search = SearchState::default();
        self.hero_items.clear();
        self.hero_index = 0;
        self.hero_prev_index = None;
        self.row_scroll.clear();

        let db = self.db.clone();
        self.rt.spawn(async move {
            let _ = db.reset_all().await;
        });
        self.persist_config();
        self.persist_library();

        self.page = Page::Home;
        self.page_changed_at = Self::now(ctx);
        self.page_nonce = self.page_nonce.wrapping_add(1);
        self.scroll_offset = 0.0;
        self.rebuild_discovery();
        self.rebuild_home(ctx);
        self.show_toast(ctx, "Reset to fresh profile");
        ctx.request_repaint();
    }

    fn hydrate_profile_files(&mut self, _ctx: &Context) {
        if let Some(library) = read_json_file::<LibraryConfig>(&self.paths.library_path) {
            for addon in library.addons {
                if self
                    .addons
                    .iter()
                    .any(|existing| existing.manifest.id == addon.manifest.id)
                {
                    continue;
                }
                let id = addon.manifest.id.clone();
                self.show_installed_in_registry.insert(id);
                self.addons.push(addon.clone());
                let db = self.db.clone();
                self.rt.spawn(async move {
                    let _ = db.upsert_addon(&addon).await;
                });
            }
            for entry in library
                .watchlist
                .into_iter()
                .chain(library.favorites)
                .chain(library.watched)
            {
                self.import_library_entry(entry);
            }
            for entry in library.progress {
                let existing = self.progress.iter().position(|item| {
                    item.media_type == entry.media_type && item.media_id == entry.media_id
                });
                let take = match existing {
                    None => true,
                    Some(index) => entry.updated_at > self.progress[index].updated_at,
                };
                if !take {
                    continue;
                }
                match existing {
                    Some(index) => self.progress[index] = entry.clone(),
                    None => self.progress.push(entry.clone()),
                }
                let db = self.db.clone();
                self.rt.spawn(async move {
                    let _ = db.progress_set(&entry).await;
                });
            }
            for entry in library.history {
                if self.history.iter().any(|existing| {
                    existing.media_type == entry.media_type
                        && existing.media_id == entry.media_id
                        && existing.created_at == entry.created_at
                }) {
                    continue;
                }
                self.history.push(entry.clone());
                let db = self.db.clone();
                self.rt.spawn(async move {
                    let _ = db
                        .history_add(
                            &entry.media_type,
                            &entry.media_id,
                            &entry.name,
                            entry.poster.as_deref(),
                        )
                        .await;
                });
            }
            self.progress
                .sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            self.progress.truncate(100);
            self.history.sort_by(|a, b| b.created_at.cmp(&a.created_at));
            self.history.truncate(200);
        }
        self.persist_config();
        self.persist_library();
    }

    fn import_library_entry(&mut self, entry: LibraryEntry) {
        match entry.kind.as_str() {
            "watchlist"
                if !self.watchlist.iter().any(|item| {
                    item.media_type == entry.media_type && item.media_id == entry.media_id
                }) =>
            {
                self.watchlist.push(entry.clone());
                let db = self.db.clone();
                self.rt.spawn(async move {
                    let _ = db.library_add(&entry).await;
                });
            }
            "favorite"
                if !self.favorites.iter().any(|item| {
                    item.media_type == entry.media_type && item.media_id == entry.media_id
                }) =>
            {
                self.favorites.push(entry.clone());
                let db = self.db.clone();
                self.rt.spawn(async move {
                    let _ = db.library_add(&entry).await;
                });
            }
            "watched" if !self.is_watched(&entry.media_type, &entry.media_id) => {
                self.watched.push(entry.clone());
                let db = self.db.clone();
                self.rt.spawn(async move {
                    let _ = db.watched_add(&entry).await;
                });
            }
            _ => {}
        }
    }

    pub fn load_addon_browser(&mut self, ctx: &Context) {
        if self.browser_loading {
            return;
        }
        self.browser_loading = true;
        self.browser_error = None;
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let result = laflix_addons::fetch_community_addons(&http)
                .await
                .map_err(|err| err.to_string());
            let _ = tx.send(AppMsg::AddonBrowser(result));
            ctx.request_repaint();
        });
    }

    // ---- hover corridor helpers ----------------------------------------

    // ---- home / discovery rows -----------------------------------------

    pub fn rebuild_discovery(&mut self) {
        self.discover_options.clear();
        for addon in self.enabled_addons() {
            for catalog in &addon.manifest.catalogs {
                if !addon
                    .manifest
                    .supports_resource("catalog", &catalog.media_type)
                {
                    continue;
                }
                let genre_extra = catalog.extra.iter().find(|extra| extra.name == "genre");
                let genres: Vec<String> = genre_extra
                    .and_then(|extra| extra.options.as_ref())
                    .and_then(|value| value.as_array())
                    .map(|list| {
                        list.iter()
                            .filter_map(|entry| {
                                entry
                                    .as_str()
                                    .map(str::to_string)
                                    .or_else(|| entry.as_i64().map(|n| n.to_string()))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let supported = catalog.extra.iter().all(|extra| {
                    !extra.is_required || matches!(extra.name.as_str(), "genre" | "search" | "skip")
                });
                if !supported {
                    continue;
                }
                self.discover_options.push(CatalogOption {
                    key: catalog_key(&addon.manifest.id, &catalog.media_type, &catalog.id),
                    addon_id: addon.manifest.id.clone(),
                    addon_name: addon.manifest.name.clone(),
                    media_type: catalog.media_type.clone(),
                    catalog_id: catalog.id.clone(),
                    label: catalog.display_name(),
                    type_label: media_type_label(&catalog.media_type),
                    genres,
                    genre_required: genre_extra.map(|extra| extra.is_required).unwrap_or(false),
                    searchable: catalog.extra.iter().any(|extra| extra.name == "search"),
                    paginated: catalog.extra.iter().any(|extra| extra.name == "skip"),
                    supported,
                });
            }
        }
        if self.discover_selected >= self.discover_options.len() {
            self.discover_selected = 0;
        }
        // Drop category selection when its catalog disappeared.
        if let Some(key) = self.categories.catalog.clone() {
            if !self
                .discover_options
                .iter()
                .any(|option| option.supported && option.key == key)
            {
                self.categories.catalog = None;
            }
        }
    }

    pub fn rebuild_home(&mut self, ctx: &Context) {
        self.home_rows.clear();
        self.row_scroll.clear();
        self.catalogs.clear();
        self.hero_items.clear();
        self.hero_index = 0;
        self.hero_prev_index = None;
        self.hero_changed_at = Self::now(ctx);
        self.rebuild_discovery();

        for addon in self.enabled_addons() {
            let mut per_addon = 0usize;
            for catalog in &addon.manifest.catalogs {
                if !addon
                    .manifest
                    .supports_resource("catalog", &catalog.media_type)
                {
                    continue;
                }
                if catalog.extra.iter().any(|extra| {
                    extra.is_required && !matches!(extra.name.as_str(), "genre" | "search" | "skip")
                }) {
                    continue;
                }
                if per_addon >= HOME_ROWS_PER_ADDON || self.home_rows.len() >= HOME_ROWS_TOTAL {
                    break;
                }
                let key = catalog_key(&addon.manifest.id, &catalog.media_type, &catalog.id);
                self.home_rows.push(HomeRow {
                    key: key.clone(),
                    addon_id: addon.manifest.id.clone(),
                    media_type: catalog.media_type.clone(),
                    catalog_id: catalog.id.clone(),
                    label: format!(
                        "{} · {}",
                        catalog.display_name(),
                        media_type_label(&catalog.media_type)
                    ),
                });
                per_addon += 1;
            }
            if self.home_rows.len() >= HOME_ROWS_TOTAL {
                break;
            }
        }

        let rows = self.home_rows.clone();
        for row in rows {
            self.ensure_catalog(
                ctx,
                &row.key,
                &row.addon_id,
                &row.media_type,
                &row.catalog_id,
                false,
            );
        }
    }

    pub fn ensure_catalog(
        &mut self,
        ctx: &Context,
        key: &str,
        addon_id: &str,
        media_type: &str,
        catalog_id: &str,
        discover: bool,
    ) {
        let map = if discover {
            &self.discover_items
        } else {
            &self.catalogs
        };
        if map.contains_key(key) {
            return;
        }
        let Some(addon) = self
            .addons
            .iter()
            .find(|addon| addon.manifest.id == addon_id && addon.enabled)
            .cloned()
        else {
            let state = LoadState::Error("Add-on is disabled or missing".into());
            if discover {
                self.discover_items.insert(key.to_string(), state);
            } else {
                self.catalogs.insert(key.to_string(), state);
            }
            return;
        };
        let state: LoadState<Vec<MetaPreview>> = LoadState::Loading;
        if discover {
            self.discover_items.insert(key.to_string(), state);
        } else {
            self.catalogs.insert(key.to_string(), state);
        }
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let key_owned = key.to_string();
        let media_type = media_type.to_string();
        let catalog_id = catalog_id.to_string();
        self.rt.spawn(async move {
            let result = laflix_addons::fetch_catalog(&http, &addon, &media_type, &catalog_id, &[])
                .await
                .map_err(|err| err.to_string());
            let _ = tx.send(AppMsg::Catalog {
                key: key_owned,
                result,
            });
            ctx.request_repaint();
        });
    }

    // ---- categories ----------------------------------------------------

    pub fn category_catalog(&self) -> Option<CatalogOption> {
        let key = self.categories.catalog.as_deref()?;
        self.discover_options
            .iter()
            .find(|option| option.key == key && option.supported)
            .cloned()
    }

    pub fn category_types(&self) -> Vec<(String, String)> {
        let mut types: Vec<(String, String)> = vec![("all".to_string(), "All".to_string())];
        for option in &self.discover_options {
            if option.supported && !types.iter().any(|(value, _)| value == &option.media_type) {
                types.push((option.media_type.clone(), option.type_label.clone()));
            }
        }
        types
    }

    pub(crate) fn reset_category_feed(&mut self) {
        self.categories.open_menu = None;
        self.categories.request_id = self.categories.request_id.wrapping_add(1);
        self.categories.items.clear();
        self.categories.loading = false;
        self.categories.loading_more = false;
        self.categories.error = None;
        self.categories.exhausted = false;
        self.categories.next_skip = 0;
    }

    pub fn set_category_type(&mut self, ctx: &Context, media_type: String) {
        if self.categories_type == media_type {
            return;
        }
        self.categories_type = media_type;
        let next_key = self
            .discover_options
            .iter()
            .find(|option| {
                option.supported
                    && (self.categories_type == "all" || option.media_type == self.categories_type)
            })
            .or_else(|| self.discover_options.iter().find(|option| option.supported))
            .map(|option| option.key.clone());
        self.categories.catalog = next_key;
        self.categories.genre.clear();
        self.categories.query.clear();
        self.categories.query_dirty = false;
        self.categories.sort = CategorySort::Default;
        self.reset_category_feed();
        self.request_category_page(ctx, false);
    }

    pub fn select_category_catalog(&mut self, ctx: &Context, key: String) {
        let Some(option) = self
            .discover_options
            .iter()
            .find(|option| option.key == key && option.supported)
            .cloned()
        else {
            return;
        };
        self.categories.catalog = Some(key);
        self.categories.genre = option.default_genre();
        self.categories.query.clear();
        self.categories.query_dirty = false;
        self.categories.sort = CategorySort::Default;
        self.reset_category_feed();
        self.request_category_page(ctx, false);
    }

    pub fn select_category_genre(&mut self, ctx: &Context, genre: String) {
        if self.categories.genre == genre {
            return;
        }
        self.categories.genre = genre;
        self.reset_category_feed();
        self.request_category_page(ctx, false);
    }

    pub fn request_category_page(&mut self, ctx: &Context, append: bool) {
        let Some(option) = self.category_catalog() else {
            self.categories.loading = false;
            self.categories.loading_more = false;
            self.categories.error = Some("No catalog selected".into());
            return;
        };
        if append
            && (self.categories.loading
                || self.categories.loading_more
                || self.categories.exhausted)
        {
            return;
        }
        if !append {
            self.categories.request_id = self.categories.request_id.wrapping_add(1);
            self.categories.query_dirty = false;
        }
        let query = self.categories.query.trim().to_string();
        let genre = if self.categories.genre.trim().is_empty() {
            option.default_genre()
        } else {
            self.categories.genre.clone()
        };
        let skip = if append { self.categories.next_skip } else { 0 };
        let mut extra: Vec<(String, String)> = Vec::new();
        if option.searchable && !query.is_empty() {
            extra.push(("search".into(), query));
        }
        if !genre.is_empty() {
            extra.push(("genre".into(), genre));
        }
        if option.paginated && skip > 0 {
            extra.push(("skip".into(), skip.to_string()));
        }
        let request_id = self.categories.request_id;
        self.categories.error = None;
        if append {
            self.categories.loading_more = true;
        } else {
            self.categories.loading = true;
            self.categories.loading_more = false;
            self.categories.exhausted = false;
            self.categories.next_skip = 0;
            self.categories.items.clear();
        }
        let Some(addon) = self
            .addons
            .iter()
            .find(|addon| addon.manifest.id == option.addon_id && addon.enabled)
            .cloned()
        else {
            self.categories.loading = false;
            self.categories.loading_more = false;
            self.categories.error = Some("Add-on is disabled or missing".into());
            return;
        };
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let media_type = option.media_type.clone();
        let catalog_id = option.catalog_id.clone();
        self.rt.spawn(async move {
            let extra_refs: Vec<(&str, &str)> = extra
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str()))
                .collect();
            let result =
                laflix_addons::fetch_catalog(&http, &addon, &media_type, &catalog_id, &extra_refs)
                    .await
                    .map_err(|err| err.to_string());
            let _ = tx.send(AppMsg::CategoryPage {
                request_id,
                append,
                result,
            });
            ctx.request_repaint();
        });
    }

    pub fn poll_category_search(&mut self, ctx: &Context, now: f64) {
        if !self.categories.query_dirty {
            return;
        }
        let Some(option) = self.category_catalog() else {
            self.categories.query_dirty = false;
            return;
        };
        if !option.searchable {
            self.categories.query_dirty = false;
            return;
        }
        let wait = 0.4;
        let elapsed = now - self.categories.query_changed_at;
        if elapsed < wait {
            ctx.request_repaint_after(Duration::from_secs_f64(wait - elapsed));
            return;
        }
        self.request_category_page(ctx, false);
    }

    pub fn sync_categories_page(&mut self, ctx: &Context) {
        if self.categories_type.is_empty() {
            self.categories_type = "all".into();
        }
        let valid: Option<CatalogOption> = self.category_catalog();
        if valid.is_none() {
            let next_key = self
                .discover_options
                .iter()
                .find(|option| {
                    option.supported
                        && (self.categories_type == "all"
                            || option.media_type == self.categories_type)
                })
                .or_else(|| self.discover_options.iter().find(|option| option.supported))
                .map(|option| option.key.clone());
            self.categories.catalog = next_key;
            self.categories.genre.clear();
            self.categories.query.clear();
            self.reset_category_feed();
            self.request_category_page(ctx, false);
            return;
        }
        if let Some(option) = valid {
            if self.categories.genre.is_empty() && option.genre_required {
                self.categories.genre = option.default_genre();
            }
            if !self.categories.loading
                && !self.categories.loading_more
                && self.categories.items.is_empty()
                && self.categories.error.is_none()
                && !self.categories.exhausted
            {
                self.request_category_page(ctx, false);
            }
        }
    }

    // ---- metadata / details --------------------------------------------

    pub fn ensure_meta(&mut self, ctx: &Context, media_type: &str, id: &str) {
        let key = meta_key(media_type, id);
        if matches!(
            self.metas.get(&key),
            Some(LoadState::Loading) | Some(LoadState::Ready(_))
        ) {
            return;
        }
        self.metas.insert(key.clone(), LoadState::Loading);
        let addons = self.enabled_addons();
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let media_type = media_type.to_string();
        let id = id.to_string();
        self.rt.spawn(async move {
            let mut last_error = String::from("no add-on provides metadata for this title");
            let mut found = None;
            for addon in addons {
                if !addon.enabled || !addon.manifest.supports_resource("meta", &media_type) {
                    continue;
                }
                match laflix_addons::fetch_meta(&http, &addon, &media_type, &id).await {
                    Ok(meta) => {
                        found = Some(meta);
                        break;
                    }
                    Err(err) => last_error = format!("{}: {err}", addon.manifest.name),
                }
            }
            let result = match found {
                Some(meta) => Ok(meta),
                None => Err(last_error),
            };
            let _ = tx.send(AppMsg::Meta { key, result });
            ctx.request_repaint();
        });
    }

    pub fn open_details(&mut self, ctx: &Context, item: MetaPreview, auto_sources: bool) {
        self.clear_hover();
        let key = meta_key(&item.media_type, &item.id);
        let preview = item.clone();
        let now = Self::now(ctx);
        self.details_nonce = self.details_nonce.wrapping_add(1);
        let nonce = self.details_nonce;
        self.details = Some(DetailsState {
            media_type: item.media_type.clone(),
            id: item.id.clone(),
            preview: item.clone(),
            nonce,
            season: None,
            episode_id: None,
            streams_open: auto_sources,
            streams: HashMap::new(),
            opened_at: now,
            scroll_to_sources: auto_sources,
            stream_filter: StreamFilter::All,
            stream_sort: StreamSort::Default,
            stream_show_all: false,
        });
        self.ensure_meta(ctx, &item.media_type, &item.id);
        if let Some(url) = &preview.background {
            self.ensure_image(ctx, url, ImageKind::Backdrop);
        }
        if let Some(url) = &preview.poster {
            self.ensure_image(ctx, url, ImageKind::Poster);
        }
        if let Some(LoadState::Ready(meta)) = self.metas.get(&key) {
            self.apply_meta_to_details(meta.clone());
        }
    }

    fn apply_meta_to_details(&mut self, meta: MetaDetail) {
        let resume_title = self.details.as_ref().and_then(|details| {
            if is_episodic_type(&details.media_type) && details.episode_id.is_none() {
                self.progress
                    .iter()
                    .find(|entry| {
                        entry.media_type == details.media_type
                            && entry.media_id == details.id
                            && entry.position_seconds > 5.0
                    })
                    .map(|entry| entry.name.clone())
            } else {
                None
            }
        });
        let Some(details) = self.details.as_mut() else {
            return;
        };
        if is_episodic_type(&details.media_type)
            && !meta.videos.is_empty()
            && details.episode_id.is_none()
        {
            let preferred = resume_title
                .as_deref()
                .and_then(|name| {
                    meta.videos.iter().find(|video| {
                        video
                            .title
                            .as_deref()
                            .map(|title| {
                                let title = title.trim();
                                !title.is_empty() && (name.ends_with(title) || title == name)
                            })
                            .unwrap_or(false)
                    })
                })
                .or_else(|| meta.videos.iter().find(|video| video.episode.is_some()))
                .or_else(|| meta.videos.first());
            if let Some(video) = preferred {
                details.episode_id = Some(video.id.clone());
                details.season = video.season;
            }
        }
    }

    pub fn details_target_id(&self) -> Option<String> {
        let details = self.details.as_ref()?;
        if is_episodic_type(&details.media_type) {
            details.episode_id.clone()
        } else {
            Some(details.id.clone())
        }
    }

    pub fn ensure_detail_streams(&mut self, ctx: &Context) {
        let Some(details) = self.details.as_ref() else {
            return;
        };
        // Streams are prefetched as soon as Details opens (and whenever the
        // selected episode changes) so pressing Play finds them already loaded.
        let Some(target) = self.details_target_id() else {
            return;
        };
        if details.streams.contains_key(&target) {
            return;
        }
        let media_type = details.media_type.clone();
        let addons: Vec<InstalledAddon> = self
            .enabled_addons()
            .into_iter()
            .filter(|addon| addon.manifest.supports_resource("stream", &media_type))
            .collect();
        if let Some(current) = self.details.as_mut() {
            current.streams.insert(target.clone(), LoadState::Loading);
        }
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let allow_local = self.settings.allow_local_addons;
        self.rt.spawn(async move {
            if addons.is_empty() {
                let _ = tx.send(AppMsg::Streams {
                    target,
                    result: Err("Install a stream-capable add-on to find sources".into()),
                });
                ctx.request_repaint();
                return;
            }
            let tasks = addons.into_iter().map(|addon| {
                let http = http.clone();
                let media_type = media_type.clone();
                let target = target.clone();
                async move {
                    let addon_name = addon.manifest.name.clone();
                    let result =
                        laflix_addons::fetch_streams(&http, &addon, &media_type, &target).await;
                    (addon_name, result)
                }
            });
            let outcomes = futures::future::join_all(tasks).await;
            let mut streams = Vec::new();
            let mut errors = Vec::new();
            for (addon_name, outcome) in outcomes {
                match outcome {
                    Ok(list) => {
                        for mut stream in list {
                            if let Some(url) = stream.url.clone() {
                                if let Err(err) =
                                    laflix_security::validate_stream_url(&url, allow_local).await
                                {
                                    stream.url = None;
                                    stream.description =
                                        Some(format!("Source blocked by LAFLIX security: {err}"));
                                }
                            }
                            streams.push(AnnotatedStream {
                                addon_name: addon_name.clone(),
                                stream,
                            });
                        }
                    }
                    Err(err) => errors.push(format!("{addon_name}: {err}")),
                }
            }
            let result = if streams.is_empty() && !errors.is_empty() {
                Err(errors.join("\n"))
            } else {
                Ok(streams)
            };
            let _ = tx.send(AppMsg::Streams { target, result });
            ctx.request_repaint();
        });
    }

    // ---- add-ons --------------------------------------------------------

    /// Ensures anime catalog support exists once per profile: if a catalog
    /// add-on is configured but no enabled add-on exposes an `anime` catalog,
    /// provision the curated Anime Kitsu add-on. The one-time marker in
    /// `config.json` means a later manual removal is respected.
    pub fn ensure_anime_addon(&mut self, ctx: &Context) {
        if self.prefs.anime_addon_provisioned || self.install_busy.is_some() {
            return;
        }
        if self.addons.is_empty() {
            return;
        }
        if self
            .addons
            .iter()
            .any(|addon| addon.manifest.id == ANIME_ADDON_ID)
        {
            self.prefs.anime_addon_provisioned = true;
            self.persist_config();
            return;
        }
        if self.addons.iter().any(|addon| {
            addon.enabled
                && addon
                    .manifest
                    .catalogs
                    .iter()
                    .any(|catalog| catalog.media_type == "anime")
        }) {
            self.prefs.anime_addon_provisioned = true;
            self.persist_config();
            return;
        }
        let has_catalog_addon = self
            .addons
            .iter()
            .any(|addon| addon.enabled && addon.manifest.supports_resource_any("catalog"));
        if !has_catalog_addon {
            return;
        }
        if let Some(url) = laflix_addons::CURATED_ADDONS
            .iter()
            .find(|entry| entry.id == ANIME_ADDON_ID)
            .map(|entry| entry.manifest_url.to_string())
        {
            self.install_addon(ctx, url);
        }
    }

    pub fn install_addon(&mut self, ctx: &Context, url: String) {
        let url = url.trim().to_string();
        if url.is_empty() || self.install_busy.is_some() {
            return;
        }
        self.addon_error = None;
        self.install_busy = Some(url.clone());
        let http = self.http.clone();
        let db = self.db.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let result = async {
                let mut addon = laflix_addons::load_manifest(&http, &url)
                    .await
                    .map_err(|err| err.to_string())?;
                addon.enabled = true;
                db.upsert_addon(&addon)
                    .await
                    .map_err(|err| err.to_string())?;
                Ok(addon)
            }
            .await;
            let _ = tx.send(AppMsg::AddonInstalled(result));
            ctx.request_repaint();
        });
    }

    pub fn set_addon_enabled(&mut self, ctx: &Context, id: &str, enabled: bool) {
        if let Some(addon) = self.addons.iter_mut().find(|addon| addon.manifest.id == id) {
            addon.enabled = enabled;
        }
        let db = self.db.clone();
        let id = id.to_string();
        self.rt.spawn(async move {
            let _ = db.set_addon_enabled(&id, enabled).await;
        });
        self.persist_library();
        self.rebuild_home(ctx);
    }

    pub fn remove_addon(&mut self, ctx: &Context, id: &str) {
        self.addons.retain(|addon| addon.manifest.id != id);
        self.show_installed_in_registry.remove(id);
        let db = self.db.clone();
        let id = id.to_string();
        self.rt.spawn(async move {
            let _ = db.remove_addon(&id).await;
        });
        self.persist_library();
        self.rebuild_home(ctx);
    }

    // ---- library --------------------------------------------------------

    pub fn toggle_library(&mut self, ctx: &Context, kind: &str, item: &MetaPreview) {
        let media_type = item.media_type.clone();
        let media_id = item.id.clone();
        let exists = self.is_in_list(kind, item);
        let kind_key = kind.to_string();
        let list = match kind {
            "watchlist" => &mut self.watchlist,
            "favorite" => &mut self.favorites,
            _ => return,
        };
        if exists {
            list.retain(|entry| !(entry.media_type == media_type && entry.media_id == media_id));
            let db = self.db.clone();
            let lookup_kind = kind.to_string();
            let media_type = media_type.clone();
            let media_id = media_id.clone();
            self.rt.spawn(async move {
                let _ = db
                    .library_remove(&media_type, &media_id, &lookup_kind)
                    .await;
            });
            self.show_toast(
                ctx,
                if kind_key == "watchlist" {
                    "Removed from My List"
                } else {
                    "Removed from favorites"
                },
            );
        } else {
            let entry = LibraryEntry {
                media_type: media_type.clone(),
                media_id: media_id.clone(),
                name: item.name.clone(),
                poster: item.poster.clone(),
                background: item.background.clone(),
                kind: kind.to_string(),
                created_at: Utc::now().to_rfc3339(),
            };
            list.insert(0, entry.clone());
            let db = self.db.clone();
            self.rt.spawn(async move {
                let _ = db.library_add(&entry).await;
            });
            self.show_toast(
                ctx,
                if kind_key == "watchlist" {
                    "Added to My List"
                } else {
                    "Added to favorites"
                },
            );
        }
        self.persist_library();
        self.refresh_library(ctx);
    }

    pub fn toggle_watched(&mut self, ctx: &Context, item: &MetaPreview) {
        let exists = self.is_watched(&item.media_type, &item.id);
        if exists {
            self.watched.retain(|entry| {
                !(entry.media_type == item.media_type && entry.media_id == item.id)
            });
            let db = self.db.clone();
            let media_type = item.media_type.clone();
            let media_id = item.id.clone();
            self.rt.spawn(async move {
                let _ = db.watched_remove(&media_type, &media_id).await;
            });
            self.show_toast(ctx, "Marked as unwatched");
        } else {
            let entry = LibraryEntry {
                media_type: item.media_type.clone(),
                media_id: item.id.clone(),
                name: item.name.clone(),
                poster: item.poster.clone(),
                background: item.background.clone(),
                kind: "watched".to_string(),
                created_at: Utc::now().to_rfc3339(),
            };
            self.watched.insert(0, entry.clone());
            // Marking watched clears the resume point so Continue Watching stays tidy.
            if self
                .progress
                .iter()
                .any(|p| p.media_type == item.media_type && p.media_id == item.id)
            {
                self.progress
                    .retain(|p| !(p.media_type == item.media_type && p.media_id == item.id));
                let db = self.db.clone();
                let media_type = item.media_type.clone();
                let media_id = item.id.clone();
                self.rt.spawn(async move {
                    let _ = db.progress_remove(&media_type, &media_id).await;
                });
            }
            let db = self.db.clone();
            self.rt.spawn(async move {
                let _ = db.watched_add(&entry).await;
            });
            self.show_toast(ctx, "Marked as watched");
        }
        self.persist_library();
        ctx.request_repaint();
    }

    pub fn mark_watched_entry(
        &mut self,
        media_type: &str,
        media_id: &str,
        name: &str,
        poster: Option<String>,
        background: Option<String>,
    ) {
        if self.is_watched(media_type, media_id) {
            return;
        }
        let entry = LibraryEntry {
            media_type: media_type.to_string(),
            media_id: media_id.to_string(),
            name: name.to_string(),
            poster,
            background,
            kind: "watched".to_string(),
            created_at: Utc::now().to_rfc3339(),
        };
        self.watched.insert(0, entry.clone());
        let db = self.db.clone();
        self.rt.spawn(async move {
            let _ = db.watched_add(&entry).await;
        });
        self.persist_library();
    }

    pub fn save_settings(&mut self, ctx: &Context) {
        let settings = self.settings.clone();
        self.saved_settings = settings.clone();
        let db = self.db.clone();
        let http = HttpClient::new(settings.allow_local_addons);
        self.http = http;
        self.rt.spawn(async move {
            let _ = db.save_settings(&settings).await;
        });
        self.persist_config();
        self.show_toast(ctx, "Settings saved");
    }

    pub fn clear_history(&mut self, ctx: &Context) {
        self.history.clear();
        self.progress.clear();
        let db = self.db.clone();
        self.rt.spawn(async move {
            let _ = db.clear_history().await;
        });
        self.persist_library();
        self.show_toast(ctx, "Watch history cleared");
    }

    pub fn refresh_library(&mut self, ctx: &Context) {
        let db = self.db.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let entries = db.library_list(None).await.unwrap_or_default();
            let history = db.history_list(120).await.unwrap_or_default();
            let progress = db.progress_list(100).await.unwrap_or_default();
            let _ = tx.send(AppMsg::Library {
                entries,
                history,
                progress,
            });
            ctx.request_repaint();
        });
    }

    // ---- search ---------------------------------------------------------

    /// Clears the search bar and its result feed (used whenever the top-bar
    /// search collapses or the user leaves the Search page).
    pub fn reset_search(&mut self) {
        self.search.query.clear();
        self.search.dirty = false;
        self.search.loading = false;
        self.search.results.clear();
        self.search.errors = 0;
        self.search.generation = self.search.generation.wrapping_add(1);
    }

    pub fn trigger_search(&mut self, ctx: &Context, query: String) {
        let trimmed = query.trim().to_string();
        if !trimmed.is_empty() {
            let lower = trimmed.to_lowercase();
            self.prefs.recent_searches.retain(|existing| {
                let existing_lower = existing.to_lowercase();
                existing_lower != lower && !lower.starts_with(&existing_lower)
            });
            self.prefs.recent_searches.insert(0, trimmed);
            self.prefs.recent_searches.truncate(5);
            let cfg = self.current_app_config();
            let path = self.paths.config_path.clone();
            self.rt.spawn(async move {
                let _ = write_json_file(&path, &cfg);
            });
        }
        self.search.generation = self.search.generation.wrapping_add(1);
        let generation = self.search.generation;
        self.search.loading = true;
        self.search.results.clear();
        self.search.errors = 0;
        self.search.dirty = false;
        let addons = self.enabled_addons();
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let mut tasks = Vec::new();
            'outer: for addon in addons {
                for catalog in &addon.manifest.catalogs {
                    if !catalog.supports_search()
                        || !addon
                            .manifest
                            .supports_resource("catalog", &catalog.media_type)
                    {
                        continue;
                    }
                    let addon = addon.clone();
                    let http = http.clone();
                    let query = query.clone();
                    let media_type = catalog.media_type.clone();
                    let catalog_id = catalog.id.clone();
                    let addon_name = addon.manifest.name.clone();
                    tasks.push(async move {
                        let result = laflix_addons::fetch_catalog(
                            &http,
                            &addon,
                            &media_type,
                            &catalog_id,
                            &[("search", query.as_str())],
                        )
                        .await;
                        (addon_name, result)
                    });
                    if tasks.len() >= 8 {
                        break 'outer;
                    }
                }
            }
            let outcomes = futures::future::join_all(tasks).await;
            let mut results = Vec::new();
            let mut seen = HashSet::new();
            let mut errors = 0usize;
            for (addon_name, outcome) in outcomes {
                match outcome {
                    Ok(items) => {
                        for item in items {
                            let key = format!("{}:{}", item.media_type, item.id);
                            if seen.insert(key) {
                                results.push((addon_name.clone(), item));
                            }
                        }
                    }
                    Err(_) => errors += 1,
                }
            }
            results.truncate(120);
            let _ = tx.send(AppMsg::Search {
                generation,
                results,
                errors,
            });
            ctx.request_repaint();
        });
    }

    pub fn poll_search(&mut self, ctx: &Context) {
        if !self.search.dirty {
            return;
        }
        let now = Self::now(ctx);
        let wait = 0.38;
        let elapsed = now - self.search.changed_at;
        if elapsed < wait {
            ctx.request_repaint_after(Duration::from_secs_f64(wait - elapsed));
            return;
        }
        let query = self.search.query.trim().to_string();
        if query.len() >= 2 {
            self.trigger_search(ctx, query);
        } else {
            self.search.dirty = false;
            self.search.loading = false;
            self.search.results.clear();
            self.search.generation = self.search.generation.wrapping_add(1);
        }
    }

    // ---- images ---------------------------------------------------------

    pub fn ensure_image(&mut self, ctx: &Context, url: &str, kind: ImageKind) {
        let url = url.trim();
        if url.is_empty()
            || self.textures.contains_key(url)
            || self.image_requested.contains(url)
            || self.image_failed.contains(url)
        {
            return;
        }
        self.image_requested.insert(url.to_string());
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let semaphore = self.image_semaphore.clone();
        let url_owned = url.to_string();
        let max_dim = match kind {
            ImageKind::Poster => POSTER_MAX_DIM,
            ImageKind::Backdrop => BACKDROP_MAX_DIM,
        };
        let cache_path = image_cache_path(&self.paths.images_dir, url, max_dim);
        let cache_path_for_task = cache_path.clone();
        self.rt.spawn(async move {
            // Disk-cache hits bypass the network semaphore entirely.
            let cache_probe = cache_path_for_task.clone();
            if let Ok(Some(image)) =
                tokio::task::spawn_blocking(move || read_image_cache(&cache_probe)).await
            {
                let _ = tx.send(AppMsg::Image {
                    url: url_owned,
                    result: Ok(image),
                });
                ctx.request_repaint();
                return;
            }
            let _permit = semaphore.acquire_owned().await.ok();
            let result = async {
                let bytes = http
                    .get_bytes(&url_owned, IMAGE_LIMIT)
                    .await
                    .map_err(|err| err.to_string())?;
                let image = tokio::task::spawn_blocking(move || {
                    let image = decode_image(&bytes, max_dim)?;
                    let _ = write_image_cache(&cache_path_for_task, &image);
                    Ok::<_, String>(image)
                })
                .await
                .map_err(|err| err.to_string())??;
                Ok::<_, String>(image)
            }
            .await;
            let _ = tx.send(AppMsg::Image {
                url: url_owned,
                result,
            });
            ctx.request_repaint();
        });
    }

    // ---- hover preview state -------------------------------------------

    pub fn clear_hover(&mut self) {
        self.hover_seed = None;
        self.hover_panel = None;
        self.hover_panel_rect = None;
        self.hover_in_panel = false;
    }

    pub fn update_hover(&mut self, ctx: &Context, signal: Option<HoverSignal>, dt: f32) {
        if self.details.is_some() || self.player.is_some() {
            self.clear_hover();
            return;
        }
        let now = Self::now(ctx);
        // Scrolling beats the preview card: any wheel input dismisses it
        // immediately and keeps it away while the scroll is in motion. The
        // floating preview sits over the pointer and would otherwise swallow
        // both the wheel and the card-hover signal underneath it.
        let scroll_delta = ctx.input(|i| {
            i.smooth_scroll_delta.y != 0.0
                || i.events
                    .iter()
                    .any(|event| matches!(event, egui::Event::MouseWheel { .. }))
        });
        if scroll_delta {
            self.hover_scroll_suppress_until = now + 0.35;
            self.clear_hover();
            return;
        }
        if now < self.hover_scroll_suppress_until {
            self.clear_hover();
            return;
        }
        let pointer = ctx.pointer_hover_pos();

        if let Some(panel) = &mut self.hover_panel {
            let card_rect = panel.rect.expand(10.0);
            let panel_rect = self.hover_panel_rect.unwrap_or(panel.rect).expand(12.0);
            let pointer_in_card = pointer.is_some_and(|p| card_rect.contains(p));
            let pointer_in_panel = pointer.is_some_and(|p| panel_rect.contains(p));
            let pointer_in_bridge = pointer.is_some_and(|p| {
                point_in_corridor(panel.rect, self.hover_panel_rect.unwrap_or(panel.rect), p)
            });
            let card_still = signal
                .as_ref()
                .is_some_and(|sig| sig.card_id == panel.card_id);
            let other_card = signal
                .as_ref()
                .is_some_and(|sig| sig.card_id != panel.card_id);

            if pointer_in_panel || pointer_in_bridge || pointer_in_card || card_still {
                // Pointer is on the preview, travelling across the bridge, or still on
                // the source card. Underlying cards under the floating preview also emit
                // hover signals — ignore them here so the preview never collapses while
                // moving to its Play button.
                panel.closing = false;
                panel.exit_since = None;
            } else if other_card {
                // Moved directly to a different card outside the preview corridor;
                // close quickly and start a new hover on that card.
                panel.closing = true;
                panel.exit_since = None;
                self.hover_seed = signal.map(|sig| HoverSeed {
                    card_id: sig.card_id,
                    since: now,
                });
            } else {
                // Grace period after leaving the card/preview corridor so the
                // pointer can travel across small gaps without collapsing the panel.
                match panel.exit_since {
                    None => panel.exit_since = Some(now),
                    Some(since) if now - since >= 0.5 => panel.closing = true,
                    _ => {}
                }
            }

            if panel.closing {
                panel.anim = (panel.anim - dt / 0.14).max(0.0);
                if panel.anim <= 0.001 {
                    self.hover_panel = None;
                    self.hover_panel_rect = None;
                }
            } else {
                panel.anim = (panel.anim + dt / 0.22).min(1.0);
            }
            ctx.request_repaint();
        } else if let Some(sig) = signal {
            match &self.hover_seed {
                Some(seed) if seed.card_id == sig.card_id => {
                    if now - seed.since >= HOVER_DELAY {
                        self.hover_panel = Some(HoverPanel {
                            card_id: sig.card_id,
                            item: sig.item,
                            rect: sig.rect,
                            anim: 0.0,
                            closing: false,
                            exit_since: None,
                        });
                        self.hover_seed = None;
                        ctx.request_repaint();
                    } else {
                        ctx.request_repaint_after(Duration::from_secs_f64(
                            (HOVER_DELAY - (now - seed.since)).max(0.01),
                        ));
                    }
                }
                _ => {
                    self.hover_seed = Some(HoverSeed {
                        card_id: sig.card_id,
                        since: now,
                    });
                    ctx.request_repaint_after(Duration::from_secs_f64(HOVER_DELAY));
                }
            }
        } else {
            self.hover_seed = None;
        }
    }

    // ---- playback -------------------------------------------------------

    pub fn start_playback(&mut self, ctx: &Context, target: PlaybackTarget) {
        self.clear_hover();
        if target.url.is_empty() && target.torrent_hash.is_some() {
            self.begin_torrent_playback(ctx, target);
            return;
        }
        let now = Self::now(ctx);
        let entry = self.progress.iter().find(|entry| {
            entry.media_type == target.media_type
                && entry.media_id == target.media_id
                && (!is_episodic_type(&target.media_type) || entry.name == target.title)
        });
        let mut start_pos = entry.map(|e| e.position_seconds).unwrap_or(0.0);
        if start_pos <= 5.0 {
            start_pos = 0.0;
        }
        if let Some(entry) = entry {
            if let Some(duration) = entry.duration_seconds {
                if duration > 0.0 && start_pos >= duration - 15.0 {
                    start_pos = 0.0;
                }
            }
        }

        let next_episode = self.next_episode_for(&target);
        let speed = clamp_playback_speed(self.prefs.playback_speed);
        let mut player = NativePlayer::new(&target.url, &target.title);
        let _ = player.set_speed(speed);
        let volume = self.settings.volume.clamp(0.0, 1.0);
        let start_error = player
            .start(start_pos, volume)
            .err()
            .map(|err| err.to_string());
        let series_id = target.series_id.clone().or_else(|| {
            if is_episodic_type(&target.media_type) {
                Some(target.media_id.clone())
            } else {
                None
            }
        });
        self.player = Some(PlayerSession {
            player,
            texture: None,
            url: target.url,
            media_type: target.media_type,
            media_id: target.media_id,
            title: target.title,
            poster: target.poster,
            addon_name: target.addon_name,
            last_save: Instant::now(),
            last_activity: now,
            scrub: None,
            seek_hover: None,
            volume: if volume > 0.0 { volume } else { 0.8 },
            muted: volume <= 0.0,
            last_volume: if volume > 0.0 { volume } else { 0.8 },
            speed,
            fullscreen: false,
            ever_played: false,
            start_error,
            stats_until: None,
            speed_menu_open: false,
            subtitle_menu_open: false,
            seeders: target.seeders,
            file_size: target.file_size,
            subtitle_tracks: Vec::new(),
            subtitles_loading: false,
            subtitles_loaded: false,
            subtitles_error: None,
            subtitle_active: None,
            subtitle_cues: Vec::new(),
            subtitle_loading_url: None,
            subtitle_offset_ms: self.prefs.subtitle_offset_ms,
            auto_sync_busy: false,
            auto_sync_status: None,
            series_id,
            series_name: target.series_name,
            episode_id: target.episode_id,
            next_episode,
            auto_next_at: None,
            auto_next_loading: false,
            marked_watched: false,
        });
        self.fetch_subtitles_for_player(ctx);
        ctx.request_repaint();
    }

    fn stop_torrent_hash(&self, hash: String) {
        let runtime = self.torrent_runtime.clone();
        self.rt.spawn(async move {
            if let Some(engine) = runtime.current().await {
                let _ = engine.stop(&hash, false).await;
            }
        });
    }

    /// Resolves a torrent infoHash into a localhost streaming bridge URL and
    /// then starts normal playback against that URL.
    fn begin_torrent_playback(&mut self, ctx: &Context, target: PlaybackTarget) {
        let Some(hash) = target.torrent_hash.clone() else {
            return;
        };
        let seq = self.torrent_seq.wrapping_add(1);
        self.torrent_seq = seq;
        let file_index = target.torrent_file_index.map(|index| index as usize);
        let title = target.title.clone();
        if let Some(previous) = self.active_torrent_hash.clone() {
            if previous != hash {
                self.active_torrent_hash = None;
                self.stop_torrent_hash(previous);
            }
        }
        self.torrent_pending = Some(TorrentPending {
            request_id: seq,
            title,
            target,
        });
        let runtime = self.torrent_runtime.clone();
        let tx = self.tx.clone();
        let ctx_task = ctx.clone();
        self.rt.spawn(async move {
            let result = async {
                let engine = runtime.engine().await?;
                let request = TorrentStreamRequest {
                    magnet: None,
                    info_hash: Some(hash),
                    file_index,
                };
                let options = TorrentOptions {
                    max_download_kbps: None,
                    max_upload_kbps: 0,
                    listen_port: None,
                    piece_deadline_ms: 0,
                };
                let status = engine
                    .start(request, options)
                    .await
                    .map_err(|err| err.to_string())?;
                status
                    .stream_url
                    .ok_or_else(|| "torrent stream URL missing".to_string())
            }
            .await;
            match result {
                Ok(url) => {
                    let _ = tx.send(AppMsg::TorrentReady {
                        request_id: seq,
                        url,
                    });
                }
                Err(error) => {
                    let _ = tx.send(AppMsg::TorrentFailed {
                        request_id: seq,
                        error,
                    });
                }
            }
            ctx_task.request_repaint();
        });
        ctx.request_repaint();
    }

    fn next_episode_for(&self, target: &PlaybackTarget) -> Option<NextEpisode> {
        if !is_episodic_type(&target.media_type) {
            return None;
        }
        let series_id = target.series_id.as_deref().unwrap_or(&target.media_id);
        let LoadState::Ready(meta) = self.metas.get(&meta_key(&target.media_type, series_id))?
        else {
            return None;
        };
        let current = target.episode_id.as_deref()?;
        let mut videos: Vec<&Video> = meta
            .videos
            .iter()
            .filter(|video| video.episode.is_some() || video.season.is_some())
            .collect();
        videos.sort_by_key(|video| (video.season.unwrap_or(0), video.episode.unwrap_or(0)));
        let pos = videos.iter().position(|video| video.id == current)?;
        let next = videos.get(pos + 1)?;
        Some(NextEpisode {
            id: next.id.clone(),
            label: episode_label(next.season, next.episode),
            title: next
                .title
                .clone()
                .filter(|title| !title.trim().is_empty())
                .unwrap_or_else(|| format!("Episode {}", next.episode.unwrap_or(0))),
        })
    }

    pub fn fetch_subtitles_for_player(&mut self, ctx: &Context) {
        let Some(session) = self.player.as_mut() else {
            return;
        };
        let media_type = session.media_type.clone();
        let media_id = session.media_id.clone();
        let subtitle_id = if is_episodic_type(&media_type) {
            session
                .episode_id
                .clone()
                .unwrap_or_else(|| media_id.clone())
        } else {
            media_id.clone()
        };
        session.subtitles_loading = true;
        session.subtitles_loaded = false;
        session.subtitles_error = None;
        let addons: Vec<InstalledAddon> = self
            .enabled_addons()
            .into_iter()
            .filter(|addon| addon.manifest.supports_resource("subtitles", &media_type))
            .collect();
        if addons.is_empty() {
            if let Some(session) = self.player.as_mut() {
                session.subtitles_loading = false;
                session.subtitles_loaded = true;
            }
            return;
        }
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let tasks = addons.into_iter().map(|addon| {
                let http = http.clone();
                let media_type = media_type.clone();
                let subtitle_id = subtitle_id.clone();
                async move {
                    let addon_name = addon.manifest.name.clone();
                    let result =
                        laflix_addons::fetch_subtitles(&http, &addon, &media_type, &subtitle_id)
                            .await;
                    (addon_name, result)
                }
            });
            let outcomes = futures::future::join_all(tasks).await;
            let mut tracks: Vec<AnnotatedSubtitle> = Vec::new();
            let mut errors: Vec<String> = Vec::new();
            let mut seen_urls: HashSet<String> = HashSet::new();
            for (addon_name, outcome) in outcomes {
                match outcome {
                    Ok(list) => {
                        for subtitle in list {
                            if let Some(url) = subtitle.url.as_deref() {
                                if seen_urls.insert(url.to_string()) {
                                    tracks.push(AnnotatedSubtitle {
                                        addon_name: addon_name.clone(),
                                        subtitle,
                                    });
                                }
                            }
                        }
                    }
                    Err(err) => errors.push(format!("{addon_name}: {err}")),
                }
            }
            tracks.truncate(80);
            let result = if tracks.is_empty() && !errors.is_empty() {
                Err(errors.join("\n"))
            } else {
                Ok(tracks)
            };
            let _ = tx.send(AppMsg::Subtitles {
                media_type,
                media_id,
                result,
            });
            ctx.request_repaint();
        });
    }

    pub fn select_subtitle(&mut self, ctx: &Context, index: Option<usize>) {
        let Some(session) = self.player.as_mut() else {
            return;
        };
        session.subtitle_active = index;
        session.subtitle_cues.clear();
        session.subtitle_loading_url = None;
        session.auto_sync_status = None;
        session.auto_sync_busy = false;
        let Some(track) = index.and_then(|i| session.subtitle_tracks.get(i)) else {
            ctx.request_repaint();
            return;
        };
        let Some(url) = track.subtitle.url.clone() else {
            return;
        };
        let media_type = session.media_type.clone();
        let media_id = session.media_id.clone();
        session.subtitle_loading_url = Some(url.clone());
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx_task = ctx.clone();
        let allow_local = self.settings.allow_local_addons;
        self.rt.spawn(async move {
            let result = async {
                laflix_security::validate_stream_url(&url, allow_local)
                    .await
                    .map_err(|err| format!("Subtitle source blocked: {err}"))?;
                laflix_addons::download_subtitle(&http, &url)
                    .await
                    .map_err(|err| err.to_string())
            }
            .await;
            let _ = tx.send(AppMsg::SubtitleFile {
                media_type,
                media_id,
                index: index.unwrap_or(0),
                url,
                result,
            });
            ctx_task.request_repaint();
        });
        ctx.request_repaint();
    }

    pub fn run_auto_sync_for_player(&mut self, ctx: &Context) {
        let Some(session) = self.player.as_mut() else {
            return;
        };
        if session.subtitle_cues.is_empty() || session.auto_sync_busy {
            session.auto_sync_status = Some("Select a subtitle track first".into());
            return;
        }
        session.auto_sync_busy = true;
        session.auto_sync_status = None;
        let media_type = session.media_type.clone();
        let media_id = session.media_id.clone();
        let url = session.url.clone();
        let cues = session.subtitle_cues.clone();
        let tx = self.tx.clone();
        let ctx_task = ctx.clone();
        self.rt.spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                laflix_player::run_auto_sync_for_url(&url, &cues)
            })
            .await
            .ok()
            .flatten();
            let _ = tx.send(AppMsg::AutoSync {
                media_type,
                media_id,
                result,
            });
            ctx_task.request_repaint();
        });
        ctx.request_repaint();
    }

    pub fn request_next_episode(&mut self, ctx: &Context, next: NextEpisode) {
        let Some(session) = self.player.as_mut() else {
            return;
        };
        if session.auto_next_loading {
            return;
        }
        let media_type = session.media_type.clone();
        let Some(series_id) = session.series_id.clone().or_else(|| {
            if is_episodic_type(&media_type) {
                Some(session.media_id.clone())
            } else {
                None
            }
        }) else {
            return;
        };
        let media_id = session.media_id.clone();
        let base = session
            .series_name
            .clone()
            .unwrap_or_else(|| session.title.clone());
        let poster = session.poster.clone();
        session.auto_next_loading = true;
        session.auto_next_at = None;
        let addons: Vec<InstalledAddon> = self
            .enabled_addons()
            .into_iter()
            .filter(|addon| addon.manifest.supports_resource("stream", &media_type))
            .collect();
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx_task = ctx.clone();
        let allow_local = self.settings.allow_local_addons;
        let next_id = next.id.clone();
        let next_label = next.label.clone();
        let next_title = next.title.clone();
        self.rt.spawn(async move {
            let tasks = addons.into_iter().map(|addon| {
                let http = http.clone();
                let next_id = next_id.clone();
                let media_type = media_type.clone();
                async move {
                    let addon_name = addon.manifest.name.clone();
                    let result =
                        laflix_addons::fetch_streams(&http, &addon, &media_type, &next_id).await;
                    (addon_name, result)
                }
            });
            let outcomes = futures::future::join_all(tasks).await;
            let mut chosen: Option<PlaybackTarget> = None;
            'outer: for (addon_name, outcome) in outcomes {
                let Ok(streams) = outcome else {
                    continue;
                };
                for stream in streams {
                    let mut direct_url: Option<String> = None;
                    if let Some(url) = stream.url.clone() {
                        if laflix_security::validate_stream_url(&url, allow_local)
                            .await
                            .is_ok()
                        {
                            direct_url = Some(url);
                        }
                    }
                    let torrent_hash = if direct_url.is_none() {
                        stream.info_hash.clone()
                    } else {
                        None
                    };
                    if direct_url.is_none() && torrent_hash.is_none() {
                        continue;
                    }
                    chosen = Some(PlaybackTarget {
                        url: direct_url.unwrap_or_default(),
                        title: format!("{base} · {next_label} · {next_title}"),
                        media_type: media_type.clone(),
                        media_id: media_id.clone(),
                        poster: poster.clone(),
                        addon_name: addon_name.clone(),
                        seeders: stream.seeders(),
                        file_size: stream.file_size_label(),
                        series_id: Some(series_id.clone()),
                        series_name: Some(base.clone()),
                        episode_id: Some(next_id.clone()),
                        torrent_hash: torrent_hash.clone(),
                        torrent_file_index: if torrent_hash.is_some() {
                            stream.file_idx
                        } else {
                            None
                        },
                    });
                    break 'outer;
                }
            }
            let result =
                chosen.ok_or_else(|| "No playable source found for the next episode".to_string());
            let _ = tx.send(AppMsg::NextEpisodeReady {
                media_type,
                media_id,
                result,
            });
            ctx_task.request_repaint();
        });
        ctx.request_repaint();
    }

    pub fn tick_player(&mut self, ctx: &Context, dt: f32) {
        let now = Self::now(ctx);
        let autoplay_next = self.settings.autoplay_next;
        let mut save_entry: Option<ProgressEntry> = None;
        let mut mark_watched: Option<(String, String, String, Option<String>)> = None;
        let mut next_to_start: Option<NextEpisode> = None;
        if let Some(session) = self.player.as_mut() {
            session.player.refresh();
            if let Some(frame) = session.player.take_frame() {
                let image =
                    ColorImage::from_rgba_unmultiplied([frame.width, frame.height], &frame.rgba);
                match &mut session.texture {
                    Some(texture) => texture.set(image, TextureOptions::LINEAR),
                    None => {
                        session.texture =
                            Some(ctx.load_texture("laflix-video", image, TextureOptions::LINEAR));
                    }
                }
                session.ever_played = true;
            }
            if session.player.state() == &PlaybackState::Playing {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
            let state = session.player.state().clone();
            if session.last_save.elapsed() >= PROGRESS_SAVE_INTERVAL {
                session.last_save = Instant::now();
                let position = session.player.position();
                if position > 5.0 && state != PlaybackState::Ended {
                    save_entry = Some(ProgressEntry {
                        media_type: session.media_type.clone(),
                        media_id: session.media_id.clone(),
                        name: session.title.clone(),
                        poster: session.poster.clone(),
                        position_seconds: position,
                        duration_seconds: session.player.duration(),
                        updated_at: Utc::now().to_rfc3339(),
                    });
                }
            }
            if state == PlaybackState::Ended {
                if !session.marked_watched {
                    session.marked_watched = true;
                    let watched_name = if is_episodic_type(&session.media_type) {
                        session
                            .series_name
                            .clone()
                            .unwrap_or_else(|| session.title.clone())
                    } else {
                        session.title.clone()
                    };
                    mark_watched = Some((
                        session.media_type.clone(),
                        session.media_id.clone(),
                        watched_name,
                        session.poster.clone(),
                    ));
                }
                if let Some(next) = session.next_episode.clone() {
                    if autoplay_next && !session.auto_next_loading {
                        let due = *session.auto_next_at.get_or_insert(now + 5.0);
                        if now >= due {
                            session.auto_next_at = None;
                            next_to_start = Some(next);
                        } else {
                            ctx.request_repaint_after(Duration::from_millis(100));
                        }
                    }
                }
            }
        }
        let _ = dt;
        if let Some(entry) = save_entry {
            self.record_progress(ctx, entry);
        }
        if let Some((media_type, media_id, name, poster)) = mark_watched {
            self.mark_watched_entry(&media_type, &media_id, &name, poster, None);
        }
        if let Some(next) = next_to_start {
            self.request_next_episode(ctx, next);
        }
    }

    pub fn record_progress(&mut self, ctx: &Context, entry: ProgressEntry) {
        if let Some(existing) = self
            .progress
            .iter_mut()
            .find(|e| e.media_type == entry.media_type && e.media_id == entry.media_id)
        {
            *existing = entry.clone();
        } else {
            self.progress.push(entry.clone());
        }
        let db = self.db.clone();
        self.rt.spawn(async move {
            let _ = db.progress_set(&entry).await;
        });
        self.persist_library();
        ctx.request_repaint();
    }

    pub fn close_player(&mut self, ctx: &Context) {
        let Some(session) = self.player.take() else {
            return;
        };
        if let Some(hash) = self.active_torrent_hash.take() {
            self.stop_torrent_hash(hash);
        }
        if session.fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        let state = session.player.state().clone();
        if !matches!(state, PlaybackState::Error(_)) {
            let position = if state == PlaybackState::Ended {
                0.0
            } else {
                session.player.position()
            };
            let entry = ProgressEntry {
                media_type: session.media_type.clone(),
                media_id: session.media_id.clone(),
                name: session.title.clone(),
                poster: session.poster.clone(),
                position_seconds: position,
                duration_seconds: session.player.duration(),
                updated_at: Utc::now().to_rfc3339(),
            };
            self.record_progress(ctx, entry);
            let history_entry = LibraryEntry {
                media_type: session.media_type.clone(),
                media_id: session.media_id.clone(),
                name: session.title.clone(),
                poster: session.poster.clone(),
                background: None,
                kind: "history".into(),
                created_at: Utc::now().to_rfc3339(),
            };
            self.history.insert(0, history_entry.clone());
            self.history.truncate(200);
            let db = self.db.clone();
            self.rt.spawn(async move {
                let _ = db
                    .history_add(
                        &history_entry.media_type,
                        &history_entry.media_id,
                        &history_entry.name,
                        history_entry.poster.as_deref(),
                    )
                    .await;
            });
            self.persist_library();
        }
        self.refresh_library(ctx);
        ctx.request_repaint();
    }

    // ---- messages -------------------------------------------------------

    pub fn handle_message(&mut self, ctx: &Context, msg: AppMsg) {
        match msg {
            AppMsg::AddonInstalled(result) => {
                let current_url = self.install_busy.clone();
                self.install_busy = None;
                match result {
                    Ok(addon) => {
                        let name = addon.manifest.name.clone();
                        self.addon_error = None;
                        self.addons
                            .retain(|existing| existing.manifest.id != addon.manifest.id);
                        self.addons.push(addon.clone());
                        self.show_installed_in_registry
                            .insert(addon.manifest.id.clone());
                        if current_url.as_deref() == Some(addon.manifest_url.as_str()) {
                            self.custom_addon_url.clear();
                        }
                        self.onboarding_busy = false;
                        self.onboarding_error = None;
                        self.show_toast(ctx, format!("Installed {name}"));
                        self.persist_library();
                        if addon.manifest.id == ANIME_ADDON_ID {
                            self.prefs.anime_addon_provisioned = true;
                            self.persist_config();
                        }
                        self.rebuild_home(ctx);
                        self.ensure_anime_addon(ctx);
                    }
                    Err(err) => {
                        if self.onboarding_busy {
                            self.onboarding_error = Some(err.clone());
                        }
                        self.onboarding_busy = false;
                        self.addon_error = Some(err);
                    }
                }
            }
            AppMsg::Catalog { key, result } => {
                let state = match result {
                    Ok(items) => LoadState::Ready(items),
                    Err(err) => LoadState::Error(err),
                };
                let items_for_hero = match &state {
                    LoadState::Ready(items) => Some(items.clone()),
                    _ => None,
                };
                let is_home_row = self.home_rows.iter().any(|row| row.key == key);
                let is_discover = self.discover_items.contains_key(&key);
                if is_home_row {
                    let row_posters: Vec<String> = match &state {
                        LoadState::Ready(items) => items
                            .iter()
                            .take(ROW_PREFETCH_POSTERS)
                            .filter_map(|item| item.poster.clone())
                            .collect(),
                        _ => Vec::new(),
                    };
                    self.catalogs.insert(key.clone(), state.clone());
                    for url in row_posters {
                        self.ensure_image(ctx, &url, ImageKind::Poster);
                    }
                    if let Some(items) = items_for_hero {
                        if self.hero_items.is_empty() && !items.is_empty() {
                            self.hero_items = items.into_iter().take(5).collect();
                            self.hero_index = 0;
                            self.hero_prev_index = None;
                            self.hero_changed_at = Self::now(ctx);
                            let urls: Vec<(Option<String>, Option<String>)> = self
                                .hero_items
                                .iter()
                                .map(|item| (item.background.clone(), item.poster.clone()))
                                .collect();
                            for (background, poster) in urls {
                                if let Some(url) = background {
                                    self.ensure_image(ctx, &url, ImageKind::Backdrop);
                                }
                                if let Some(url) = poster {
                                    self.ensure_image(ctx, &url, ImageKind::Poster);
                                }
                            }
                        }
                    }
                }
                if is_discover {
                    self.discover_items.insert(key.clone(), state);
                } else if !is_home_row {
                    self.discover_items.insert(key, state);
                }
                ctx.request_repaint();
            }
            AppMsg::CategoryPage {
                request_id,
                append,
                result,
            } => {
                if request_id != self.categories.request_id {
                    return;
                }
                self.categories.loading = false;
                self.categories.loading_more = false;
                match result {
                    Ok(items) => {
                        let batch_len = items.len();
                        if append {
                            for item in items {
                                if !self.categories.items.iter().any(|existing| {
                                    existing.id == item.id && existing.media_type == item.media_type
                                }) {
                                    self.categories.items.push(item);
                                }
                            }
                        } else {
                            let mut deduped: Vec<MetaPreview> = Vec::with_capacity(items.len());
                            for item in items {
                                if !deduped.iter().any(|existing| {
                                    existing.id == item.id && existing.media_type == item.media_type
                                }) {
                                    deduped.push(item);
                                }
                            }
                            self.categories.items = deduped;
                        }
                        let paginated = self
                            .category_catalog()
                            .map(|o| o.paginated)
                            .unwrap_or(false);
                        self.categories.next_skip += batch_len;
                        if !paginated || batch_len == 0 || self.categories.next_skip >= 6000 {
                            self.categories.exhausted = true;
                        }
                        let urls: Vec<String> = self
                            .categories
                            .items
                            .iter()
                            .take(96)
                            .filter_map(|item| item.poster.clone())
                            .collect();
                        for url in urls {
                            self.ensure_image(ctx, &url, ImageKind::Poster);
                        }
                    }
                    Err(err) => {
                        if !append {
                            self.categories.items.clear();
                        }
                        self.categories.error = Some(err);
                    }
                }
                ctx.request_repaint();
            }
            AppMsg::Meta { key, result } => match result {
                Ok(meta) => {
                    if let Some(details) = &self.details {
                        if meta_key(&details.media_type, &details.id) == key {
                            self.apply_meta_to_details(meta.clone());
                        }
                    }
                    if let Some(url) = &meta.preview.background {
                        self.ensure_image(ctx, url, ImageKind::Backdrop);
                    }
                    if let Some(url) = &meta.preview.poster {
                        self.ensure_image(ctx, url, ImageKind::Poster);
                    }
                    self.metas.insert(key, LoadState::Ready(meta));
                }
                Err(err) => {
                    self.metas.insert(key, LoadState::Error(err));
                }
            },
            AppMsg::Streams { target, result } => {
                if let Some(details) = &mut self.details {
                    let state = match result {
                        Ok(list) => LoadState::Ready(list),
                        Err(err) => LoadState::Error(err),
                    };
                    details.streams.insert(target, state);
                }
            }
            AppMsg::Image { url, result } => {
                self.image_requested.remove(&url);
                match result {
                    Ok(image) => {
                        let texture = ctx.load_texture(url.clone(), image, TextureOptions::LINEAR);
                        self.textures.insert(url, texture);
                    }
                    Err(_) => {
                        self.image_failed.insert(url);
                    }
                }
            }
            AppMsg::Search {
                generation,
                results,
                errors,
            } => {
                if generation != self.search.generation {
                    return;
                }
                self.search.loading = false;
                self.search.errors = errors;
                self.search.results = results;
                self.search.dirty = false;
                let posters: Vec<String> = self
                    .search
                    .results
                    .iter()
                    .filter_map(|(_, item)| item.poster.clone())
                    .collect();
                for url in posters {
                    self.ensure_image(ctx, &url, ImageKind::Poster);
                }
            }
            AppMsg::Library {
                entries,
                history,
                progress,
            } => {
                self.watchlist.clear();
                self.favorites.clear();
                for entry in entries {
                    match entry.kind.as_str() {
                        "watchlist" => self.watchlist.push(entry),
                        "favorite" => self.favorites.push(entry),
                        _ => {}
                    }
                }
                self.history = history;
                self.progress = progress;
            }
            AppMsg::AddonBrowser(result) => {
                self.browser_loading = false;
                match result {
                    Ok(list) => {
                        if list.is_empty() {
                            self.browser_error =
                                Some("The community add-on collection came back empty.".into());
                        } else {
                            self.browser_error = None;
                        }
                        self.browser_addons = list;
                    }
                    Err(err) => {
                        self.browser_error = Some(err);
                    }
                }
                ctx.request_repaint();
            }
            AppMsg::Subtitles {
                media_type,
                media_id,
                result,
            } => {
                if let Some(session) = self.player.as_mut() {
                    if session.media_type == media_type && session.media_id == media_id {
                        session.subtitles_loading = false;
                        session.subtitles_loaded = true;
                        match result {
                            Ok(tracks) => {
                                session.subtitle_tracks = tracks;
                                session.subtitles_error = None;
                            }
                            Err(err) => {
                                session.subtitle_tracks.clear();
                                session.subtitles_error = Some(err);
                            }
                        }
                    }
                }
                ctx.request_repaint();
            }
            AppMsg::SubtitleFile {
                media_type,
                media_id,
                index,
                url,
                result,
            } => {
                if let Some(session) = self.player.as_mut() {
                    if session.media_type == media_type
                        && session.media_id == media_id
                        && session.subtitle_active == Some(index)
                        && session.subtitle_loading_url.as_deref() == Some(url.as_str())
                    {
                        session.subtitle_loading_url = None;
                        match result {
                            Ok(bytes) => {
                                let cues = laflix_player::parse_subtitles(&bytes);
                                if cues.is_empty() {
                                    session.auto_sync_status =
                                        Some("Subtitle file contained no usable cues".into());
                                } else {
                                    session.subtitle_cues = cues;
                                    session.auto_sync_status = None;
                                }
                            }
                            Err(err) => {
                                session.auto_sync_status =
                                    Some(format!("Subtitle download failed: {err}"));
                            }
                        }
                    }
                }
                ctx.request_repaint();
            }
            AppMsg::AutoSync {
                media_type,
                media_id,
                result,
            } => {
                let mut offset_update: Option<i32> = None;
                let mut toast_message: Option<String> = None;
                if let Some(session) = self.player.as_mut() {
                    if session.media_type == media_type && session.media_id == media_id {
                        session.auto_sync_busy = false;
                        match result {
                            Some(ms) => {
                                let ms = ms.clamp(-MAX_SUBTITLE_OFFSET_MS, MAX_SUBTITLE_OFFSET_MS);
                                session.subtitle_offset_ms = ms;
                                session.auto_sync_status = Some(format!("Auto synced {ms:+} ms"));
                                offset_update = Some(ms);
                                toast_message = Some(format!("Subtitles auto-synced ({ms:+} ms)"));
                            }
                            None => {
                                session.auto_sync_status = Some(
                                    "Auto sync could not lock onto speech — adjust manually".into(),
                                );
                            }
                        }
                    }
                }
                if let Some(ms) = offset_update {
                    self.prefs.subtitle_offset_ms = ms;
                    self.persist_config();
                }
                if let Some(message) = toast_message {
                    self.show_toast(ctx, message);
                }
                ctx.request_repaint();
            }
            AppMsg::TorrentReady { request_id, url } => {
                if self
                    .torrent_pending
                    .as_ref()
                    .is_some_and(|pending| pending.request_id == request_id)
                {
                    if let Some(mut pending) = self.torrent_pending.take() {
                        if let Some(hash) = pending.target.torrent_hash.clone() {
                            if let Some(previous) = self.active_torrent_hash.replace(hash.clone()) {
                                if previous != hash {
                                    self.stop_torrent_hash(previous);
                                }
                            }
                        }
                        pending.target.url = url;
                        self.start_playback(ctx, pending.target);
                    }
                }
            }
            AppMsg::TorrentFailed { request_id, error } => {
                if self
                    .torrent_pending
                    .as_ref()
                    .is_some_and(|pending| pending.request_id == request_id)
                {
                    self.torrent_pending = None;
                    self.show_toast(
                        ctx,
                        format!("Torrent failed: {}", theme::truncate(&error, 120)),
                    );
                }
            }
            AppMsg::NextEpisodeReady {
                media_type,
                media_id,
                result,
            } => {
                let mut next_target: Option<PlaybackTarget> = None;
                let mut next_error: Option<String> = None;
                if let Some(session) = self.player.as_mut() {
                    if session.media_type == media_type && session.media_id == media_id {
                        session.auto_next_loading = false;
                        match result {
                            Ok(target) => next_target = Some(target),
                            Err(err) => next_error = Some(err),
                        }
                    }
                }
                if let Some(target) = next_target {
                    self.start_playback(ctx, target);
                } else if let Some(err) = next_error {
                    self.show_toast(ctx, format!("Next episode: {err}"));
                }
            }
        }
    }

    pub fn preview_for_library_entry(entry: &LibraryEntry) -> MetaPreview {
        MetaPreview {
            id: entry.media_id.clone(),
            media_type: entry.media_type.clone(),
            name: entry.name.clone(),
            poster: entry.poster.clone(),
            background: entry.background.clone(),
            ..Default::default()
        }
    }

    pub fn preview_for_progress(entry: &ProgressEntry) -> MetaPreview {
        MetaPreview {
            id: entry.media_id.clone(),
            media_type: entry.media_type.clone(),
            name: entry.name.clone(),
            poster: entry.poster.clone(),
            ..Default::default()
        }
    }
}

pub fn episode_label(season: Option<u32>, episode: Option<u32>) -> String {
    match (season, episode) {
        (Some(season), Some(episode)) => format!("S{season}E{episode}"),
        (None, Some(episode)) => format!("E{episode}"),
        (Some(season), None) => format!("S{season}"),
        (None, None) => "Episode".into(),
    }
}

pub fn format_speed_label(speed: f64) -> String {
    if (speed - speed.round()).abs() < 0.005 {
        format!("{speed:.0}×")
    } else {
        let text = format!("{speed:.2}");
        format!("{}×", text.trim_end_matches('0').trim_end_matches('.'))
    }
}

pub fn filter_browser_addons(
    addons: &[InstalledAddon],
    query: &str,
    filter: BrowserFilter,
) -> Vec<InstalledAddon> {
    let tokens: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    addons
        .iter()
        .filter(|addon| {
            let manifest = &addon.manifest;
            if !filter.matches(manifest) {
                return false;
            }
            if tokens.is_empty() {
                return true;
            }
            let haystack = format!(
                "{} {} {} {}",
                manifest.name,
                manifest.id,
                manifest.description.as_deref().unwrap_or(""),
                addon.manifest_url
            )
            .to_lowercase();
            tokens.iter().all(|token| haystack.contains(token))
        })
        .cloned()
        .collect()
}

/// Pointer test for the convex hull of the source card and the floating preview.
/// Keeps the preview open while the cursor travels from the card to the Play button.
fn point_in_corridor(rect_a: Rect, rect_b: Rect, point: Pos2) -> bool {
    if rect_a.contains(point) || rect_b.contains(point) {
        return true;
    }
    let mut points = vec![
        rect_a.left_top(),
        rect_a.right_top(),
        rect_a.right_bottom(),
        rect_a.left_bottom(),
        rect_b.left_top(),
        rect_b.right_top(),
        rect_b.right_bottom(),
        rect_b.left_bottom(),
    ];
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup_by(|a, b| (*a - *b).length_sq() < 0.01);
    if points.len() < 3 {
        return rect_a.union(rect_b).contains(point);
    }
    let mut lower: Vec<Pos2> = Vec::new();
    for &p in &points {
        while lower.len() >= 2
            && cross_product(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0
        {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<Pos2> = Vec::new();
    for &p in points.iter().rev() {
        while upper.len() >= 2
            && cross_product(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0
        {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    if lower.len() < 3 {
        return rect_a.union(rect_b).contains(point);
    }
    let mut sign = 0.0f32;
    for index in 0..lower.len() {
        let a = lower[index];
        let b = lower[(index + 1) % lower.len()];
        let cross = cross_product(a, b, point);
        if cross.abs() > 0.01 {
            let current = cross.signum();
            if sign == 0.0 {
                sign = current;
            } else if current != sign {
                return false;
            }
        }
    }
    true
}

fn cross_product(o: Pos2, a: Pos2, b: Pos2) -> f32 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

pub fn catalog_key(addon_id: &str, media_type: &str, catalog_id: &str) -> String {
    format!("{addon_id}|{media_type}|{catalog_id}")
}

pub fn meta_key(media_type: &str, id: &str) -> String {
    format!("{media_type}:{id}")
}

/// Episodic media types share the episode picker, per-episode streams and
/// next-episode autoplay flow.
pub fn is_episodic_type(media_type: &str) -> bool {
    matches!(media_type, "series" | "anime")
}

pub fn media_type_label(media_type: &str) -> String {
    match media_type {
        "movie" => "Movies".into(),
        "series" => "Series".into(),
        "anime" => "Anime".into(),
        "channel" => "Channels".into(),
        "tv" => "TV".into(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => "Catalog".into(),
            }
        }
    }
}

static CACHE_TMP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn prune_image_cache(dir: &Path, max_bytes: u64) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();
    let mut total = 0u64;
    for entry in entries.flatten() {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        total += metadata.len();
        files.push((modified, metadata.len(), entry.path()));
    }
    if total <= max_bytes {
        return;
    }
    files.sort_by_key(|(modified, _, _)| *modified);
    let target = max_bytes * 3 / 4;
    for (_, len, path) in files {
        if total <= target {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

fn image_cache_path(dir: &Path, url: &str, max_dim: u32) -> PathBuf {
    dir.join(format!("{:016x}-{max_dim}.rgba", fnv1a64(url.as_bytes())))
}

fn write_image_cache(path: &Path, image: &ColorImage) -> std::io::Result<()> {
    let [width, height] = image.resolution();
    let raw = image.as_raw();
    let mut bytes = Vec::with_capacity(16 + raw.len());
    bytes.extend_from_slice(IMAGE_CACHE_MAGIC);
    bytes.extend_from_slice(&(width as u32).to_le_bytes());
    bytes.extend_from_slice(&(height as u32).to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(raw);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let seq = CACHE_TMP_COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
    let tmp = path.with_extension(format!("tmp{}-{seq}", std::process::id()));
    std::fs::write(&tmp, &bytes)?;
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(path);
        if std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    Ok(())
}

fn read_image_cache(path: &Path) -> Option<ColorImage> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() < 16 || metadata.len() > 64 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if &bytes[0..4] != IMAGE_CACHE_MAGIC {
        return None;
    }
    let width = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    let height = u32::from_le_bytes(bytes[8..12].try_into().ok()?) as usize;
    if width == 0 || height == 0 || width > IMAGE_CACHE_MAX_SIDE || height > IMAGE_CACHE_MAX_SIDE {
        return None;
    }
    let expected = width.checked_mul(height)?.checked_mul(4)?.checked_add(16)?;
    if bytes.len() != expected {
        return None;
    }
    Some(ColorImage::from_rgba_unmultiplied(
        [width, height],
        &bytes[16..],
    ))
}

fn decode_image(bytes: &[u8], max_dim: u32) -> Result<ColorImage, String> {
    let image = image::load_from_memory(bytes).map_err(|err| err.to_string())?;
    let image = image.thumbnail(max_dim, max_dim);
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        rgba.as_raw(),
    ))
}

impl Drop for LaflixApp {
    fn drop(&mut self) {
        if let Some(mut session) = self.player.take() {
            session.player.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use laflix_core::models::Manifest;

    #[test]
    fn hover_corridor_covers_card_to_preview_gap() {
        let card = Rect::from_min_max(Pos2::new(100.0, 300.0), Pos2::new(280.0, 570.0));
        let panel = Rect::from_min_max(Pos2::new(50.0, 100.0), Pos2::new(390.0, 530.0));
        // Inside the gap between the card and the floating preview.
        assert!(point_in_corridor(card, panel, Pos2::new(120.0, 290.0)));
        assert!(point_in_corridor(card, panel, Pos2::new(250.0, 280.0)));
        // Inside each rect and far away.
        assert!(point_in_corridor(card, panel, Pos2::new(150.0, 400.0)));
        assert!(point_in_corridor(card, panel, Pos2::new(100.0, 200.0)));
        assert!(!point_in_corridor(card, panel, Pos2::new(700.0, 800.0)));
    }

    #[test]
    fn browser_filter_matches_query_and_resource() {
        let make = |id: &str, name: &str, resources: Vec<&str>| InstalledAddon {
            manifest_url: format!("https://example.com/{id}/manifest.json"),
            manifest: Manifest {
                id: id.into(),
                name: name.into(),
                description: Some(format!("{name} description")),
                resources: resources
                    .into_iter()
                    .map(|r| laflix_core::models::ResourceRef::Name(r.into()))
                    .collect(),
                types: vec!["movie".into()],
                ..Default::default()
            },
            enabled: true,
            installed_at: String::new(),
        };
        let addons = vec![
            make("a", "Alpha Streams", vec!["stream"]),
            make("b", "Beta Subtitles", vec!["subtitles"]),
            make("c", "Gamma Catalog", vec!["catalog"]),
        ];
        assert_eq!(
            filter_browser_addons(&addons, "", BrowserFilter::All).len(),
            3
        );
        assert_eq!(
            filter_browser_addons(&addons, "beta", BrowserFilter::All)[0]
                .manifest
                .id,
            "b"
        );
        assert_eq!(
            filter_browser_addons(&addons, "", BrowserFilter::Streams)[0]
                .manifest
                .id,
            "a"
        );
        assert_eq!(
            filter_browser_addons(&addons, "", BrowserFilter::Subtitles).len(),
            1
        );
        assert!(filter_browser_addons(&addons, "nope", BrowserFilter::All).is_empty());
    }

    #[test]
    fn image_cache_roundtrip_and_rejects_corruption() {
        let dir = std::env::temp_dir().join(format!("laflix-image-cache-{}", std::process::id()));
        let path = image_cache_path(&dir, "https://example.com/poster.jpg", 480);
        let _ = std::fs::remove_file(&path);
        let image = ColorImage::from_rgba_unmultiplied(
            [2, 2],
            &[
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
        );
        write_image_cache(&path, &image).expect("write cache");
        let loaded = read_image_cache(&path).expect("read cache");
        assert_eq!(loaded.resolution(), [2, 2]);
        assert_eq!(loaded.as_raw(), image.as_raw());

        std::fs::write(&path, b"bad cache").expect("corrupt cache");
        assert!(read_image_cache(&path).is_none());
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }
}
