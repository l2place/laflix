use std::path::PathBuf;

use crate::{LaflixError, Result};

/// Filesystem roots for a LAFLIX install. Environment overrides win so
/// development runs can keep their data away from the real profile.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub db_path: PathBuf,
    pub config_path: PathBuf,
    pub library_path: PathBuf,
    pub images_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub downloads_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Result<Self> {
        let data_dir = env_path("LAFLIX_DATA_DIR")
            .or_else(|| dirs::data_dir().map(|root| root.join("LAFLIX")));
        let cache_dir = env_path("LAFLIX_CACHE_DIR")
            .or_else(|| dirs::cache_dir().map(|root| root.join("LAFLIX")));

        let data_dir = data_dir.ok_or_else(|| {
            LaflixError::Config("could not resolve a data directory; set LAFLIX_DATA_DIR".into())
        })?;
        let cache_dir = cache_dir.unwrap_or_else(|| data_dir.join("cache"));

        let paths = Self {
            db_path: data_dir.join("laflix.db"),
            config_path: data_dir.join("config.json"),
            library_path: data_dir.join("library.json"),
            images_dir: cache_dir.join("images"),
            logs_dir: data_dir.join("logs"),
            downloads_dir: data_dir.join("downloads"),
            data_dir,
            cache_dir,
        };
        paths.ensure()?;
        Ok(paths)
    }

    pub fn ensure(&self) -> Result<()> {
        for dir in [
            &self.data_dir,
            &self.cache_dir,
            &self.images_dir,
            &self.logs_dir,
            &self.downloads_dir,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}
