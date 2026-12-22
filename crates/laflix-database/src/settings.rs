use laflix_core::config::HomeConfig;
use laflix_core::{LaflixError, Result, Settings};
use serde_json::Value;
use sqlx::Row;

use crate::{map_sqlx, now, Database};

pub const SETTING_APP: &str = "app";
pub const SETTING_HOME_CONFIG: &str = "home_config";

impl Database {
    pub async fn get_setting(&self, key: &str) -> Result<Option<Value>> {
        let row = sqlx::query("SELECT value_json FROM settings WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx)?;
        match row {
            Some(row) => {
                let raw: String = row.try_get("value_json").map_err(map_sqlx)?;
                serde_json::from_str(&raw)
                    .map(Some)
                    .map_err(|e| LaflixError::Database(format!("corrupt setting '{key}': {e}")))
            }
            None => Ok(None),
        }
    }

    pub async fn set_setting(&self, key: &str, value: &Value) -> Result<()> {
        let raw = serde_json::to_string(value)
            .map_err(|e| LaflixError::Database(format!("serialize setting: {e}")))?;
        sqlx::query(
            "INSERT INTO settings (key, value_json, updated_at) VALUES (?, ?, ?)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        )
        .bind(key)
        .bind(raw)
        .bind(now().to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn delete_setting(&self, key: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM settings WHERE key = ?")
            .bind(key)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(res.rows_affected() > 0)
    }

    /// Load the settings document, filling missing sections from defaults.
    pub async fn get_settings(&self) -> Result<Settings> {
        match self.get_setting(SETTING_APP).await? {
            Some(value) => serde_json::from_value(value)
                .map_err(|e| LaflixError::Database(format!("corrupt settings document: {e}"))),
            None => Ok(Settings::default()),
        }
    }

    pub async fn save_settings(&self, settings: &Settings) -> Result<()> {
        let value = serde_json::to_value(settings)
            .map_err(|e| LaflixError::Database(format!("serialize settings: {e}")))?;
        self.set_setting(SETTING_APP, &value).await
    }

    pub async fn get_home_config(&self) -> Result<HomeConfig> {
        match self.get_setting(SETTING_HOME_CONFIG).await? {
            Some(value) => Ok(serde_json::from_value(value).unwrap_or_default()),
            None => Ok(HomeConfig::default()),
        }
    }

    pub async fn save_home_config(&self, config: &HomeConfig) -> Result<()> {
        let value = serde_json::to_value(config)
            .map_err(|e| LaflixError::Database(format!("serialize home config: {e}")))?;
        self.set_setting(SETTING_HOME_CONFIG, &value).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn settings_roundtrip_and_defaults() {
        let db = Database::connect_memory().await.unwrap();
        let defaults = db.get_settings().await.unwrap();
        assert_eq!(defaults.playback.preferred_quality, "auto");

        let mut s = defaults.clone();
        s.general.language = "de".into();
        s.streaming.torrent_max_download_kbps = Some(2048);
        db.save_settings(&s).await.unwrap();
        let loaded = db.get_settings().await.unwrap();
        assert_eq!(loaded.general.language, "de");
        assert_eq!(loaded.streaming.torrent_max_download_kbps, Some(2048));
        assert!(loaded.playback.auto_play_next);

        assert!(db.delete_setting("missing").await.unwrap() == false);
    }

    #[tokio::test]
    async fn home_config_roundtrip() {
        let db = Database::connect_memory().await.unwrap();
        let mut cfg = db.get_home_config().await.unwrap();
        assert!(!cfg.rows.is_empty());
        cfg.rows.truncate(2);
        db.save_home_config(&cfg).await.unwrap();
        assert_eq!(db.get_home_config().await.unwrap().rows.len(), 2);
    }
}
