use serde::{Deserialize, Serialize};

use super::stream::SourceType;

/// Complete user settings document. Stored as JSON in the `settings` table
/// under the key `app`; unknown/missing fields fall back to defaults so old
/// config files survive upgrades.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub general: GeneralSettings,
    pub playback: PlaybackSettings,
    pub streaming: StreamingSettings,
    pub addons: AddonSettings,
    pub appearance: AppearanceSettings,
    pub privacy: PrivacySettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            general: GeneralSettings::default(),
            playback: PlaybackSettings::default(),
            streaming: StreamingSettings::default(),
            addons: AddonSettings::default(),
            appearance: AppearanceSettings::default(),
            privacy: PrivacySettings::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct GeneralSettings {
    /// UI language tag (BCP 47). The UI ships English strings; the value is
    /// forwarded to metadata requests where applicable.
    pub language: String,
    /// `home` | `library` | `discover`
    pub default_page: String,
    /// `home` | `restore_last`
    pub startup_behavior: String,
    /// Reopen the last watched title on launch.
    pub resume_last_session: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            language: "en".into(),
            default_page: "home".into(),
            startup_behavior: "home".into(),
            resume_last_session: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct PlaybackSettings {
    /// `auto` | `1080p` | `720p` | `480p` | `4k`
    pub preferred_quality: String,
    pub preferred_audio_language: String,
    /// Preferred subtitle language; `None` / empty = off.
    pub subtitle_language: String,
    /// `embedded` (in-app player, default) | `auto` (embedded when available) | `mpv`
    pub player_engine: String,
    /// `ask` | `always` | `never`
    pub resume_behavior: String,
    pub auto_play_next: bool,
    /// Subtitle font scale percentage passed to mpv (`--sub-scale`).
    pub subtitle_scale: u32,
    /// Automatically mark an item completed at this percentage.
    pub completed_threshold: u32,
    /// Seconds skipped by ArrowLeft / ArrowRight (and the skip buttons).
    pub skip_seconds: u32,
    /// Seconds skipped by Shift+ArrowLeft / Shift+ArrowRight.
    pub skip_long_seconds: u32,
}

impl Default for PlaybackSettings {
    fn default() -> Self {
        Self {
            preferred_quality: "auto".into(),
            preferred_audio_language: "en".into(),
            subtitle_language: String::new(),
            player_engine: "embedded".into(),
            resume_behavior: "always".into(),
            auto_play_next: true,
            subtitle_scale: 100,
            completed_threshold: 92,
            skip_seconds: 10,
            skip_long_seconds: 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct StreamingSettings {
    pub auto_select_source: bool,
    /// Highest acceptable resolution for automatic selection (`auto` = no cap).
    pub max_quality: String,
    pub preferred_languages: Vec<String>,
    /// Ordered source-type preference, highest first.
    pub source_preferences: Vec<SourceType>,
    pub torrent_download_dir: String,
    /// Download cap in KiB/s; `None` = unlimited.
    pub torrent_max_download_kbps: Option<u32>,
    /// Upload cap in KiB/s. Upload is disabled at the engine level; this is
    /// kept as `Some(0)` and documented as non-negotiable in the UI.
    pub torrent_max_upload_kbps: u32,
    pub torrent_listen_port: Option<u16>,
    /// Stop the torrent and remove partial data when playback ends.
    pub torrent_stop_after_playback: bool,
    pub torrent_piece_deadline_ms: u32,
    pub addon_timeout_seconds: u64,
}

impl Default for StreamingSettings {
    fn default() -> Self {
        Self {
            auto_select_source: true,
            max_quality: "auto".into(),
            preferred_languages: vec!["en".into()],
            source_preferences: SourceType::default_preference(),
            torrent_download_dir: String::new(),
            torrent_max_download_kbps: None,
            torrent_max_upload_kbps: 0,
            torrent_listen_port: None,
            torrent_stop_after_playback: true,
            torrent_piece_deadline_ms: 30_000,
            addon_timeout_seconds: 20,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct AddonSettings {
    pub auto_check_updates: bool,
    pub health_check_interval_minutes: u32,
    /// Add-ons the user explicitly disabled at the global level; individual
    /// enable/disable lives on each installed add-on record.
    pub allow_local_network_addons: bool,
}

impl Default for AddonSettings {
    fn default() -> Self {
        Self {
            auto_check_updates: true,
            health_check_interval_minutes: 120,
            allow_local_network_addons: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct AppearanceSettings {
    /// `dark` | `black`
    pub theme: String,
    pub accent_color: String,
    /// `sm` | `md` | `lg`
    pub poster_size: String,
    pub reduce_motion: bool,
    /// `auto` (enabled when a D-pad / TV user agent is detected) | `on` | `off`
    pub tv_mode: String,
    pub show_titles_on_cards: bool,
    pub backdrop_quality: String,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            accent_color: "#E50914".into(),
            poster_size: "md".into(),
            reduce_motion: false,
            tv_mode: "auto".into(),
            show_titles_on_cards: true,
            backdrop_quality: "high".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct PrivacySettings {
    pub save_watch_history: bool,
    pub save_search_history: bool,
    pub recently_watched_on_home: bool,
    /// Placeholder for the future opt-in diagnostics pipeline. LAFLIX ships no
    /// telemetry endpoint, so this stays a local-only flag and is documented as such.
    pub analytics_enabled: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            save_watch_history: true,
            save_search_history: true,
            recently_watched_on_home: true,
            analytics_enabled: false,
        }
    }
}
