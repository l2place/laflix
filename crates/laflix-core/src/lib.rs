pub mod config;
pub mod error;
pub mod models;
pub mod profile;
pub mod settings;

pub use config::AppPaths;
pub use error::{LaflixError, Result};
pub use profile::{
    clamp_playback_speed, parse_imported_profile, read_json_file, write_json_file, AppConfig,
    ImportedProfile, LaflixBackup, LibraryConfig, BACKUP_FORMAT, BACKUP_VERSION,
    MAX_PLAYBACK_SPEED, MAX_SUBTITLE_OFFSET_MS, MIN_PLAYBACK_SPEED, PLAYBACK_SPEED_PRESETS,
};
pub use settings::Settings;
