use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Filesystem layout for LAFLIX. Every directory is derived from the OS data /
/// cache directories unless `LAFLIX_DATA_DIR` overrides the root, which keeps
/// tests and portable installs from touching the real profile.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub download_dir: PathBuf,
    pub db_path: PathBuf,
    pub secret_key_path: PathBuf,
    pub addons_dir: PathBuf,
    pub subtitles_dir: PathBuf,
    pub images_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        let data_dir = std::env::var_os("LAFLIX_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::data_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("LAFLIX")
            });
        let cache_root = std::env::var_os("LAFLIX_CACHE_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::cache_dir()
                    .unwrap_or_else(|| data_dir.clone())
                    .join("LAFLIX")
            });
        Self::from_roots(data_dir, cache_root)
    }

    pub fn from_roots(data_dir: PathBuf, cache_dir: PathBuf) -> Self {
        let logs_dir = data_dir.join("logs");
        let download_dir = data_dir.join("downloads");
        let db_path = data_dir.join("laflix.db");
        let secret_key_path = data_dir.join("secret.key");
        let addons_dir = data_dir.join("addons");
        let subtitles_dir = cache_dir.join("subtitles");
        let images_dir = cache_dir.join("images");
        Self {
            data_dir,
            cache_dir,
            logs_dir,
            download_dir,
            db_path,
            secret_key_path,
            addons_dir,
            subtitles_dir,
            images_dir,
        }
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        for dir in [
            &self.data_dir,
            &self.cache_dir,
            &self.logs_dir,
            &self.download_dir,
            &self.addons_dir,
            &self.subtitles_dir,
            &self.images_dir,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn db_url(&self) -> String {
        sqlite_url(&self.db_path)
    }
}

/// Build a SQLx-compatible SQLite URL for a path, creating the parent directory.
pub fn sqlite_url(path: &Path) -> String {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    format!("sqlite://{}?mode=rwc", path.to_string_lossy().replace('\\', "/"))
}

/// Reference to a catalog exposed by an add-on. `addon_id = None` means "the
/// first enabled add-on that serves this catalog", which keeps default config
/// valid when the user reinstalls Cinemeta under a new id.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub struct CatalogRef {
    #[serde(default)]
    pub addon_id: Option<String>,
    #[serde(rename = "type")]
    pub media_type: String,
    pub id: String,
}

impl CatalogRef {
    pub fn new(media_type: &str, id: &str) -> Self {
        Self {
            addon_id: None,
            media_type: media_type.to_string(),
            id: id.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HomeRowSource {
    Catalog(CatalogRef),
    /// A genre-filtered view of a catalog, e.g. `movie/top` with `genre=Sci-Fi`.
    Genre {
        #[serde(default)]
        addon_id: Option<String>,
        #[serde(rename = "type")]
        media_type: String,
        catalog_id: String,
        genre: String,
    },
    ContinueWatching,
    Watchlist,
    RecentlyWatched,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HomeRowConfig {
    pub key: String,
    pub title: String,
    /// `poster` | `wide` | `continue`
    pub layout: String,
    pub source: HomeRowSource,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

/// User-editable homepage composition. Stored in the `settings` table under
/// `home_config` and served to the frontend through `/api/home`; the UI never
/// hardcodes catalog content, only renders what this resolves to.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HomeConfig {
    pub hero: Vec<CatalogRef>,
    pub rows: Vec<HomeRowConfig>,
}

impl Default for HomeConfig {
    fn default() -> Self {
        let catalog_row = |key: &str, title: &str, layout: &str, t: &str, id: &str| HomeRowConfig {
            key: key.to_string(),
            title: title.to_string(),
            layout: layout.to_string(),
            source: HomeRowSource::Catalog(CatalogRef::new(t, id)),
            enabled: true,
        };
        let genre_row = |key: &str, title: &str, layout: &str, t: &str, id: &str, genre: &str| HomeRowConfig {
            key: key.to_string(),
            title: title.to_string(),
            layout: layout.to_string(),
            source: HomeRowSource::Genre {
                addon_id: None,
                media_type: t.to_string(),
                catalog_id: id.to_string(),
                genre: genre.to_string(),
            },
            enabled: true,
        };
        Self {
            hero: vec![
                CatalogRef::new("movie", "top"),
                CatalogRef::new("series", "top"),
            ],
            rows: vec![
                HomeRowConfig {
                    key: "continue".into(),
                    title: "Continue Watching".into(),
                    layout: "continue".into(),
                    source: HomeRowSource::ContinueWatching,
                    enabled: true,
                },
                catalog_row("trending", "Trending Now", "wide", "movie", "top"),
                HomeRowConfig {
                    key: "watchlist".into(),
                    title: "Your Watchlist".into(),
                    layout: "poster".into(),
                    source: HomeRowSource::Watchlist,
                    enabled: true,
                },
                catalog_row("popular-movies", "Popular Movies", "poster", "movie", "top"),
                catalog_row("popular-series", "Popular TV Shows", "poster", "series", "top"),
                catalog_row("new-movies", "New Releases", "wide", "movie", "year"),
                catalog_row("new-series", "New Series", "poster", "series", "year"),
                catalog_row("top-movies", "Top Rated Movies", "poster", "movie", "imdbRating"),
                catalog_row("top-series", "Top Rated Series", "poster", "series", "imdbRating"),
                genre_row("action-adventure", "Action & Adventure", "wide", "movie", "top", "Action"),
                genre_row("science-fiction", "Science Fiction", "poster", "movie", "top", "Sci-Fi"),
                genre_row("horror", "Horror", "wide", "movie", "top", "Horror"),
                genre_row("comedy", "Comedy", "poster", "movie", "top", "Comedy"),
                genre_row("documentaries", "Documentaries", "wide", "movie", "top", "Documentary"),
                genre_row("anime", "Anime", "poster", "series", "top", "Animation"),
                HomeRowConfig {
                    key: "recent".into(),
                    title: "Recently Watched".into(),
                    layout: "poster".into(),
                    source: HomeRowSource::RecentlyWatched,
                    enabled: true,
                },
            ],
        }
    }
}
