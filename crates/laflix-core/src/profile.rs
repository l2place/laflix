use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::models::{InstalledAddon, LibraryEntry, ProgressEntry};
use crate::{LaflixError, Result, Settings};

pub const MIN_PLAYBACK_SPEED: f64 = 0.25;
pub const MAX_PLAYBACK_SPEED: f64 = 100.0;
pub const MAX_SUBTITLE_OFFSET_MS: i32 = 60_000;

pub const PLAYBACK_SPEED_PRESETS: &[f64] = &[
    0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 5.0, 8.0, 10.0, 25.0, 50.0, 100.0,
];

pub fn clamp_playback_speed(speed: f64) -> f64 {
    if !speed.is_finite() {
        return 1.0;
    }
    // Snap to two decimals so repeated +/- steps don't accumulate float noise.
    let clamped = speed.clamp(MIN_PLAYBACK_SPEED, MAX_PLAYBACK_SPEED);
    (clamped * 100.0).round() / 100.0
}

/// Human-readable JSON kept in `%APPDATA%\LAFLIX\config.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppConfig {
    pub settings: Settings,
    pub playback_speed: f64,
    pub subtitle_offset_ms: i32,
    pub subtitles_enabled: bool,
    pub recent_searches: Vec<String>,
    pub fit_mode: u8,
    /// One-time migration marker: anime catalog support (Anime Kitsu) has been
    /// provisioned for this profile. Removing the add-on afterwards is respected.
    pub anime_addon_provisioned: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            playback_speed: 1.0,
            subtitle_offset_ms: 0,
            subtitles_enabled: true,
            recent_searches: Vec::new(),
            fit_mode: 0,
            anime_addon_provisioned: false,
        }
    }
}

impl AppConfig {
    pub fn normalize(&mut self) {
        self.settings.normalize();
        self.playback_speed = clamp_playback_speed(self.playback_speed);
        self.subtitle_offset_ms = self
            .subtitle_offset_ms
            .clamp(-MAX_SUBTITLE_OFFSET_MS, MAX_SUBTITLE_OFFSET_MS);
        self.fit_mode = self.fit_mode.min(2);
        let mut cleaned: Vec<String> = Vec::new();
        for query in self.recent_searches.drain(..) {
            let query = query.trim().to_string();
            if query.is_empty()
                || cleaned
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(&query))
            {
                continue;
            }
            if cleaned.len() >= 5 {
                break;
            }
            cleaned.push(query);
        }
        self.recent_searches = cleaned;
    }
}

/// Human-readable JSON kept in `%APPDATA%\LAFLIX\library.json`.
/// Mirrors saved lists, watched titles, resume points, history and installed add-ons.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LibraryConfig {
    pub watchlist: Vec<LibraryEntry>,
    pub favorites: Vec<LibraryEntry>,
    pub watched: Vec<LibraryEntry>,
    pub progress: Vec<ProgressEntry>,
    pub history: Vec<LibraryEntry>,
    pub addons: Vec<InstalledAddon>,
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub const BACKUP_FORMAT: &str = "laflix-backup";
pub const BACKUP_VERSION: u32 = 1;

/// Single-file export containing both `config.json` and `library.json` data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LaflixBackup {
    pub format: String,
    pub version: u32,
    pub exported_at: String,
    pub config: AppConfig,
    pub library: LibraryConfig,
}

impl Default for LaflixBackup {
    fn default() -> Self {
        Self {
            format: BACKUP_FORMAT.into(),
            version: BACKUP_VERSION,
            exported_at: String::new(),
            config: AppConfig::default(),
            library: LibraryConfig::default(),
        }
    }
}

impl LaflixBackup {
    pub fn new(config: AppConfig, library: LibraryConfig, exported_at: String) -> Self {
        let mut backup = Self {
            format: BACKUP_FORMAT.into(),
            version: BACKUP_VERSION,
            exported_at,
            config,
            library,
        };
        backup.normalize();
        backup
    }

    pub fn normalize(&mut self) {
        self.config.normalize();
        self.format = BACKUP_FORMAT.into();
    }
}

/// Result of importing a user-selected JSON file. Combined backups carry both
/// config and library; plain `config.json` / `library.json` files are accepted too.
#[derive(Debug, Clone)]
pub enum ImportedProfile {
    Backup(LaflixBackup),
    ConfigOnly(AppConfig),
    LibraryOnly(LibraryConfig),
}

pub fn parse_imported_profile(bytes: &[u8]) -> Result<ImportedProfile> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|err| LaflixError::Config(format!("not valid JSON: {err}")))?;
    let is_backup = value.get("format").and_then(|v| v.as_str()) == Some(BACKUP_FORMAT)
        || (value.get("config").is_some() && value.get("library").is_some());
    if is_backup {
        let mut backup: LaflixBackup = serde_json::from_value(value)
            .map_err(|err| LaflixError::Config(format!("invalid LAFLIX backup: {err}")))?;
        if backup.version > BACKUP_VERSION {
            return Err(LaflixError::Config(format!(
                "backup version {} is newer than supported version {}",
                backup.version, BACKUP_VERSION
            )));
        }
        backup.normalize();
        return Ok(ImportedProfile::Backup(backup));
    }
    if value.get("settings").is_some() && value.get("watchlist").is_none() {
        let mut config: AppConfig = serde_json::from_value(value)
            .map_err(|err| LaflixError::Config(format!("invalid config.json: {err}")))?;
        config.normalize();
        return Ok(ImportedProfile::ConfigOnly(config));
    }
    if value.get("watchlist").is_some()
        || value.get("addons").is_some()
        || value.get("progress").is_some()
        || value.get("watched").is_some()
    {
        let library: LibraryConfig = serde_json::from_value(value)
            .map_err(|err| LaflixError::Config(format!("invalid library.json: {err}")))?;
        return Ok(ImportedProfile::LibraryOnly(library));
    }
    Err(LaflixError::Config(
        "file is not a LAFLIX backup, config.json or library.json".into(),
    ))
}

pub fn read_json_file<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Write pretty JSON through a sibling temp file, then replace the target.
pub fn write_json_file<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(value)?;
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = temp_sibling(path, seq);
    std::fs::write(&tmp, bytes)?;
    if std::fs::rename(&tmp, path).is_err() {
        // Windows rename does not replace existing files.
        let _ = std::fs::remove_file(path);
        std::fs::rename(&tmp, path).map_err(|err| {
            let _ = std::fs::remove_file(&tmp);
            LaflixError::Config(format!("write {}: {err}", path.display()))
        })?;
    }
    Ok(())
}

fn temp_sibling(path: &Path, seq: u64) -> PathBuf {
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "laflix".into());
    let tmp_name = format!(".{file_name}.{}.{}.tmp", std::process::id(), seq);
    path.with_file_name(tmp_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_and_offset_are_clamped() {
        assert_eq!(clamp_playback_speed(0.0), MIN_PLAYBACK_SPEED);
        assert_eq!(clamp_playback_speed(1000.0), MAX_PLAYBACK_SPEED);
        assert_eq!(clamp_playback_speed(f64::NAN), 1.0);
        assert!((clamp_playback_speed(1.256) - 1.26).abs() < 1e-9);

        let mut config = AppConfig {
            playback_speed: 500.0,
            subtitle_offset_ms: 999_999,
            ..Default::default()
        };
        config.normalize();
        assert_eq!(config.playback_speed, MAX_PLAYBACK_SPEED);
        assert_eq!(config.subtitle_offset_ms, MAX_SUBTITLE_OFFSET_MS);
    }

    #[test]
    fn profile_json_roundtrip() {
        let path =
            std::env::temp_dir().join(format!("laflix-profile-test-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let config = AppConfig {
            playback_speed: 2.5,
            subtitle_offset_ms: -250,
            ..Default::default()
        };
        write_json_file(&path, &config).expect("write config");
        let loaded: AppConfig = read_json_file(&path).expect("read config");
        assert_eq!(loaded, config);
        let library = LibraryConfig {
            watchlist: vec![LibraryEntry {
                media_type: "movie".into(),
                media_id: "tt1".into(),
                name: "One".into(),
                kind: "watchlist".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        write_json_file(&path, &library).expect("overwrite");
        let loaded: LibraryConfig = read_json_file(&path).expect("read library");
        assert_eq!(loaded.watchlist.len(), 1);
        assert_eq!(loaded.watchlist[0].name, "One");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn backup_roundtrip_and_flexible_import() {
        let config = AppConfig {
            playback_speed: 5.0,
            subtitle_offset_ms: 300,
            ..Default::default()
        };
        let library = LibraryConfig {
            watchlist: vec![LibraryEntry {
                media_type: "movie".into(),
                media_id: "tt9".into(),
                name: "Backup".into(),
                kind: "watchlist".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let backup = LaflixBackup::new(
            config.clone(),
            library.clone(),
            "2026-12-27T00:00:00Z".into(),
        );
        let json = serde_json::to_vec(&backup).expect("serialize backup");
        match parse_imported_profile(&json).expect("parse backup") {
            ImportedProfile::Backup(loaded) => {
                assert_eq!(loaded.format, BACKUP_FORMAT);
                assert_eq!(loaded.config.playback_speed, 5.0);
                assert_eq!(loaded.library.watchlist.len(), 1);
            }
            other => panic!("expected backup, got {other:?}"),
        }

        let config_json = serde_json::to_vec(&config).unwrap();
        assert!(matches!(
            parse_imported_profile(&config_json).unwrap(),
            ImportedProfile::ConfigOnly(_)
        ));
        let library_json = serde_json::to_vec(&library).unwrap();
        assert!(matches!(
            parse_imported_profile(&library_json).unwrap(),
            ImportedProfile::LibraryOnly(_)
        ));
        assert!(parse_imported_profile(b"{\"hello\":1}").is_err());
        assert!(parse_imported_profile(b"not json").is_err());
    }
}
