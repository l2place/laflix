use std::path::Path;

use chrono::Utc;
use laflix_core::models::{InstalledAddon, LibraryEntry, Manifest, ProgressEntry};
use laflix_core::{AppConfig, LaflixError, LibraryConfig, Result, Settings};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

const SCHEMA: &str = include_str!("../../../migrations/0001_init.sql");
const SCHEMA_WATCHED: &str = include_str!("../../../migrations/0002_watched.sql");
const SETTINGS_KEY: &str = "settings";

#[derive(Debug, Clone)]
pub struct Database {
    pool: SqlitePool,
}

impl Database {
    pub async fn connect(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal);
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .map_err(|err| LaflixError::Database(format!("open {}: {err}", path.display())))?;
        sqlx::raw_sql(SCHEMA)
            .execute(&pool)
            .await
            .map_err(|err| LaflixError::Database(format!("apply schema: {err}")))?;
        sqlx::raw_sql(SCHEMA_WATCHED)
            .execute(&pool)
            .await
            .map_err(|err| LaflixError::Database(format!("apply watched schema: {err}")))?;
        Ok(Self { pool })
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    // ---- backup / reset --------------------------------------------------

    pub async fn reset_all(&self) -> Result<()> {
        for table in [
            "addons",
            "settings",
            "library_items",
            "watch_progress",
            "watch_history",
            "watched_items",
        ] {
            sqlx::query(&format!("DELETE FROM {table}"))
                .execute(&self.pool)
                .await
                .map_err(db_err)?;
        }
        Ok(())
    }

    /// Replace all user data with an imported backup (settings + library).
    pub async fn replace_profile(&self, config: &AppConfig, library: &LibraryConfig) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(db_err)?;
        for table in [
            "addons",
            "settings",
            "library_items",
            "watch_progress",
            "watch_history",
            "watched_items",
        ] {
            sqlx::query(&format!("DELETE FROM {table}"))
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        }

        let mut settings = config.settings.clone();
        settings.normalize();
        let settings_json = serde_json::to_string(&settings)?;
        sqlx::query("INSERT INTO settings (key, value_json, updated_at) VALUES (?, ?, ?)")
            .bind(SETTINGS_KEY)
            .bind(settings_json)
            .bind(now())
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;

        for addon in &library.addons {
            let manifest_json = serde_json::to_string(&addon.manifest)?;
            sqlx::query(
                "INSERT INTO addons (id, manifest_url, manifest_json, enabled, installed_at)
                 VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT(id) DO UPDATE SET
                    manifest_url = excluded.manifest_url,
                    manifest_json = excluded.manifest_json,
                    enabled = excluded.enabled",
            )
            .bind(&addon.manifest.id)
            .bind(&addon.manifest_url)
            .bind(manifest_json)
            .bind(i64::from(addon.enabled))
            .bind(if addon.installed_at.is_empty() {
                now()
            } else {
                addon.installed_at.clone()
            })
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        for (entries, kind) in [
            (&library.watchlist, "watchlist"),
            (&library.favorites, "favorite"),
        ] {
            for entry in entries {
                sqlx::query(
                    "INSERT OR REPLACE INTO library_items
                        (media_type, media_id, name, poster, background, kind, created_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&entry.media_type)
                .bind(&entry.media_id)
                .bind(&entry.name)
                .bind(&entry.poster)
                .bind(&entry.background)
                .bind(kind)
                .bind(&entry.created_at)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
            }
        }

        for entry in &library.watched {
            sqlx::query(
                "INSERT OR REPLACE INTO watched_items
                    (media_type, media_id, name, poster, background, watched_at)
                 VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(&entry.media_type)
            .bind(&entry.media_id)
            .bind(&entry.name)
            .bind(&entry.poster)
            .bind(&entry.background)
            .bind(&entry.created_at)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        for entry in &library.progress {
            sqlx::query(
                "INSERT OR REPLACE INTO watch_progress
                    (media_type, media_id, name, poster, position_seconds, duration_seconds, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&entry.media_type)
            .bind(&entry.media_id)
            .bind(&entry.name)
            .bind(&entry.poster)
            .bind(entry.position_seconds)
            .bind(entry.duration_seconds)
            .bind(&entry.updated_at)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        for entry in &library.history {
            sqlx::query(
                "INSERT INTO watch_history (media_type, media_id, name, poster, watched_at)
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(&entry.media_type)
            .bind(&entry.media_id)
            .bind(&entry.name)
            .bind(&entry.poster)
            .bind(if entry.created_at.is_empty() {
                now()
            } else {
                entry.created_at.clone()
            })
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        tx.commit().await.map_err(db_err)?;
        Ok(())
    }

    // ---- settings -------------------------------------------------------

    pub async fn load_settings(&self) -> Result<Settings> {
        let row = sqlx::query("SELECT value_json FROM settings WHERE key = ?")
            .bind(SETTINGS_KEY)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        let mut settings = match row {
            Some(row) => {
                let raw: String = row.try_get("value_json").map_err(db_err)?;
                serde_json::from_str::<Settings>(&raw).unwrap_or_default()
            }
            None => Settings::default(),
        };
        settings.normalize();
        Ok(settings)
    }

    pub async fn save_settings(&self, settings: &Settings) -> Result<()> {
        let mut settings = settings.clone();
        settings.normalize();
        let json = serde_json::to_string(&settings)?;
        sqlx::query(
            "INSERT INTO settings (key, value_json, updated_at) VALUES (?, ?, ?)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        )
        .bind(SETTINGS_KEY)
        .bind(json)
        .bind(now())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    // ---- add-ons --------------------------------------------------------

    pub async fn list_addons(&self) -> Result<Vec<InstalledAddon>> {
        let rows = sqlx::query(
            "SELECT manifest_url, manifest_json, enabled, installed_at FROM addons ORDER BY installed_at ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        let mut addons = Vec::with_capacity(rows.len());
        for row in rows {
            let manifest_url: String = row.try_get("manifest_url").map_err(db_err)?;
            let manifest_json: String = row.try_get("manifest_json").map_err(db_err)?;
            let enabled: i64 = row.try_get("enabled").map_err(db_err)?;
            let installed_at: String = row.try_get("installed_at").map_err(db_err)?;
            let manifest: Manifest = serde_json::from_str(&manifest_json).unwrap_or_default();
            addons.push(InstalledAddon {
                manifest_url,
                manifest,
                enabled: enabled != 0,
                installed_at,
            });
        }
        Ok(addons)
    }

    pub async fn upsert_addon(&self, addon: &InstalledAddon) -> Result<()> {
        let manifest_json = serde_json::to_string(&addon.manifest)?;
        sqlx::query(
            "INSERT INTO addons (id, manifest_url, manifest_json, enabled, installed_at)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                manifest_url = excluded.manifest_url,
                manifest_json = excluded.manifest_json,
                enabled = excluded.enabled",
        )
        .bind(&addon.manifest.id)
        .bind(&addon.manifest_url)
        .bind(manifest_json)
        .bind(i64::from(addon.enabled))
        .bind(&addon.installed_at)
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn set_addon_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        sqlx::query("UPDATE addons SET enabled = ? WHERE id = ?")
            .bind(i64::from(enabled))
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn remove_addon(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM addons WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    // ---- library --------------------------------------------------------

    pub async fn library_add(&self, entry: &LibraryEntry) -> Result<()> {
        sqlx::query(
            "INSERT INTO library_items (media_type, media_id, name, poster, background, kind, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(media_type, media_id, kind) DO UPDATE SET
                name = excluded.name,
                poster = excluded.poster,
                background = excluded.background",
        )
        .bind(&entry.media_type)
        .bind(&entry.media_id)
        .bind(&entry.name)
        .bind(&entry.poster)
        .bind(&entry.background)
        .bind(&entry.kind)
        .bind(&entry.created_at)
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn library_remove(&self, media_type: &str, media_id: &str, kind: &str) -> Result<()> {
        sqlx::query("DELETE FROM library_items WHERE media_type = ? AND media_id = ? AND kind = ?")
            .bind(media_type)
            .bind(media_id)
            .bind(kind)
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn library_list(&self, kind: Option<&str>) -> Result<Vec<LibraryEntry>> {
        let rows = if let Some(kind) = kind {
            sqlx::query(
                "SELECT media_type, media_id, name, poster, background, kind, created_at
                 FROM library_items WHERE kind = ? ORDER BY created_at DESC",
            )
            .bind(kind)
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?
        } else {
            sqlx::query(
                "SELECT media_type, media_id, name, poster, background, kind, created_at
                 FROM library_items ORDER BY created_at DESC",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?
        };

        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            entries.push(LibraryEntry {
                media_type: row.try_get("media_type").map_err(db_err)?,
                media_id: row.try_get("media_id").map_err(db_err)?,
                name: row.try_get("name").map_err(db_err)?,
                poster: row.try_get("poster").map_err(db_err)?,
                background: row.try_get("background").map_err(db_err)?,
                kind: row.try_get("kind").map_err(db_err)?,
                created_at: row.try_get("created_at").map_err(db_err)?,
            });
        }
        Ok(entries)
    }

    // ---- progress / history --------------------------------------------

    pub async fn progress_remove(&self, media_type: &str, media_id: &str) -> Result<()> {
        sqlx::query("DELETE FROM watch_progress WHERE media_type = ? AND media_id = ?")
            .bind(media_type)
            .bind(media_id)
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn progress_set(&self, entry: &ProgressEntry) -> Result<()> {
        sqlx::query(
            "INSERT INTO watch_progress
                (media_type, media_id, name, poster, position_seconds, duration_seconds, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(media_type, media_id) DO UPDATE SET
                name = excluded.name,
                poster = excluded.poster,
                position_seconds = excluded.position_seconds,
                duration_seconds = excluded.duration_seconds,
                updated_at = excluded.updated_at",
        )
        .bind(&entry.media_type)
        .bind(&entry.media_id)
        .bind(&entry.name)
        .bind(&entry.poster)
        .bind(entry.position_seconds)
        .bind(entry.duration_seconds)
        .bind(&entry.updated_at)
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn progress_list(&self, limit: i64) -> Result<Vec<ProgressEntry>> {
        let rows = sqlx::query(
            "SELECT media_type, media_id, name, poster, position_seconds, duration_seconds, updated_at
             FROM watch_progress
             WHERE position_seconds > 5
             ORDER BY updated_at DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            entries.push(ProgressEntry {
                media_type: row.try_get("media_type").map_err(db_err)?,
                media_id: row.try_get("media_id").map_err(db_err)?,
                name: row.try_get("name").map_err(db_err)?,
                poster: row.try_get("poster").map_err(db_err)?,
                position_seconds: row.try_get("position_seconds").map_err(db_err)?,
                duration_seconds: row.try_get("duration_seconds").map_err(db_err)?,
                updated_at: row.try_get("updated_at").map_err(db_err)?,
            });
        }
        Ok(entries)
    }

    pub async fn history_add(
        &self,
        media_type: &str,
        media_id: &str,
        name: &str,
        poster: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO watch_history (media_type, media_id, name, poster, watched_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(media_type)
        .bind(media_id)
        .bind(name)
        .bind(poster)
        .bind(now())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn history_list(&self, limit: i64) -> Result<Vec<LibraryEntry>> {
        let rows = sqlx::query(
            "SELECT media_type, media_id, name, poster, watched_at
             FROM watch_history ORDER BY watched_at DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            entries.push(LibraryEntry {
                media_type: row.try_get("media_type").map_err(db_err)?,
                media_id: row.try_get("media_id").map_err(db_err)?,
                name: row.try_get("name").map_err(db_err)?,
                poster: row.try_get("poster").map_err(db_err)?,
                background: None,
                kind: "history".into(),
                created_at: row.try_get("watched_at").map_err(db_err)?,
            });
        }
        Ok(entries)
    }

    pub async fn clear_history(&self) -> Result<()> {
        sqlx::query("DELETE FROM watch_history")
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        sqlx::query("DELETE FROM watch_progress")
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    // ---- watched titles --------------------------------------------------

    pub async fn watched_add(&self, entry: &LibraryEntry) -> Result<()> {
        sqlx::query(
            "INSERT INTO watched_items (media_type, media_id, name, poster, background, watched_at)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT(media_type, media_id) DO UPDATE SET
                name = excluded.name,
                poster = excluded.poster,
                background = excluded.background,
                watched_at = excluded.watched_at",
        )
        .bind(&entry.media_type)
        .bind(&entry.media_id)
        .bind(&entry.name)
        .bind(&entry.poster)
        .bind(&entry.background)
        .bind(&entry.created_at)
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn watched_remove(&self, media_type: &str, media_id: &str) -> Result<()> {
        sqlx::query("DELETE FROM watched_items WHERE media_type = ? AND media_id = ?")
            .bind(media_type)
            .bind(media_id)
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn watched_list(&self, limit: i64) -> Result<Vec<LibraryEntry>> {
        let rows = sqlx::query(
            "SELECT media_type, media_id, name, poster, background, watched_at
             FROM watched_items ORDER BY watched_at DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            entries.push(LibraryEntry {
                media_type: row.try_get("media_type").map_err(db_err)?,
                media_id: row.try_get("media_id").map_err(db_err)?,
                name: row.try_get("name").map_err(db_err)?,
                poster: row.try_get("poster").map_err(db_err)?,
                background: row.try_get("background").map_err(db_err)?,
                kind: "watched".into(),
                created_at: row.try_get("watched_at").map_err(db_err)?,
            });
        }
        Ok(entries)
    }
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

fn db_err(err: sqlx::Error) -> LaflixError {
    LaflixError::Database(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use laflix_core::models::Manifest;

    #[tokio::test]
    async fn store_roundtrip() {
        let path = std::env::temp_dir().join(format!(
            "laflix-db-test-{}-{:?}.db",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Database::connect(&path).await.expect("connect");

        let settings = Settings {
            skip_seconds: 15,
            volume: 0.42,
            ..Default::default()
        };
        db.save_settings(&settings).await.expect("save settings");
        let loaded = db.load_settings().await.expect("load settings");
        assert_eq!(loaded.skip_seconds, 15);
        assert!((loaded.volume - 0.42).abs() < 1e-6);

        let addon = InstalledAddon {
            manifest_url: "https://example.com/manifest.json".into(),
            manifest: Manifest {
                id: "com.example.test".into(),
                name: "Test Addon".into(),
                version: "1.0.0".into(),
                ..Default::default()
            },
            enabled: true,
            installed_at: "2026-01-01T00:00:00Z".into(),
        };
        db.upsert_addon(&addon).await.expect("upsert addon");
        let addons = db.list_addons().await.expect("list addons");
        assert_eq!(addons.len(), 1);
        assert_eq!(addons[0].manifest.name, "Test Addon");
        db.set_addon_enabled("com.example.test", false)
            .await
            .expect("toggle");
        assert!(!db.list_addons().await.unwrap()[0].enabled);

        let entry = LibraryEntry {
            media_type: "movie".into(),
            media_id: "tt0000001".into(),
            name: "Test Movie".into(),
            poster: Some("https://example.com/poster.jpg".into()),
            background: None,
            kind: "watchlist".into(),
            created_at: "2026-01-01T00:00:00Z".into(),
        };
        db.library_add(&entry).await.expect("add library");
        db.library_add(&entry).await.expect("add library twice");
        let list = db.library_list(Some("watchlist")).await.expect("list");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Test Movie");
        db.library_remove("movie", "tt0000001", "watchlist")
            .await
            .expect("remove");
        assert!(db.library_list(None).await.unwrap().is_empty());

        let progress = ProgressEntry {
            media_type: "movie".into(),
            media_id: "tt0000001".into(),
            name: "Test Movie".into(),
            poster: None,
            position_seconds: 120.5,
            duration_seconds: Some(3600.0),
            updated_at: "2026-01-01T00:00:00Z".into(),
        };
        db.progress_set(&progress).await.expect("progress");
        let list = db.progress_list(10).await.expect("progress list");
        assert_eq!(list.len(), 1);
        assert!((list[0].position_seconds - 120.5).abs() < 1e-6);

        db.history_add("movie", "tt0000001", "Test Movie", None)
            .await
            .expect("history");
        assert_eq!(db.history_list(10).await.unwrap().len(), 1);

        let watched = LibraryEntry {
            media_type: "series".into(),
            media_id: "tt0000002".into(),
            name: "Watched Show".into(),
            poster: None,
            background: None,
            kind: "watched".into(),
            created_at: "2026-01-02T00:00:00Z".into(),
        };
        db.watched_add(&watched).await.expect("watched add");
        let watched_list = db.watched_list(10).await.expect("watched list");
        assert_eq!(watched_list.len(), 1);
        assert_eq!(watched_list[0].kind, "watched");
        db.progress_remove("movie", "tt0000001")
            .await
            .expect("progress remove");
        assert!(db.progress_list(10).await.unwrap().is_empty());
        db.watched_remove("series", "tt0000002")
            .await
            .expect("watched remove");
        assert!(db.watched_list(10).await.unwrap().is_empty());

        db.clear_history().await.expect("clear history");
        assert!(db.history_list(10).await.unwrap().is_empty());

        db.remove_addon("com.example.test")
            .await
            .expect("remove addon");
        assert!(db.list_addons().await.unwrap().is_empty());

        db.pool().close().await;
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn replace_profile_and_reset() {
        let path = std::env::temp_dir().join(format!(
            "laflix-db-backup-test-{}-{:?}.db",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Database::connect(&path).await.expect("connect");

        let mut config = AppConfig::default();
        config.settings.skip_seconds = 25;
        config.playback_speed = 2.5;
        config.subtitle_offset_ms = 400;
        let addon = InstalledAddon {
            manifest_url: "https://example.com/manifest.json".into(),
            manifest: Manifest {
                id: "com.example.backup".into(),
                name: "Backup Addon".into(),
                version: "1.0.0".into(),
                ..Default::default()
            },
            enabled: true,
            installed_at: "2026-01-01T00:00:00Z".into(),
        };
        let entry = |kind: &str, id: &str, name: &str| LibraryEntry {
            media_type: "movie".into(),
            media_id: id.into(),
            name: name.into(),
            poster: None,
            background: None,
            kind: kind.into(),
            created_at: "2026-01-03T00:00:00Z".into(),
        };
        let library = LibraryConfig {
            watchlist: vec![entry("watchlist", "tt10", "Watch me")],
            favorites: vec![entry("favorite", "tt11", "Fav")],
            watched: vec![entry("watched", "tt12", "Done")],
            progress: vec![ProgressEntry {
                media_type: "movie".into(),
                media_id: "tt10".into(),
                name: "Watch me".into(),
                poster: None,
                position_seconds: 42.0,
                duration_seconds: Some(120.0),
                updated_at: "2026-01-04T00:00:00Z".into(),
            }],
            history: vec![entry("history", "tt12", "Done")],
            addons: vec![addon],
        };
        db.replace_profile(&config, &library)
            .await
            .expect("replace profile");
        let loaded_settings = db.load_settings().await.expect("settings");
        assert_eq!(loaded_settings.skip_seconds, 25);
        assert_eq!(db.list_addons().await.unwrap().len(), 1);
        assert_eq!(db.library_list(Some("watchlist")).await.unwrap().len(), 1);
        assert_eq!(db.library_list(Some("favorite")).await.unwrap().len(), 1);
        assert_eq!(db.watched_list(10).await.unwrap().len(), 1);
        assert_eq!(
            db.progress_list(10).await.unwrap()[0].position_seconds,
            42.0
        );
        assert_eq!(db.history_list(10).await.unwrap().len(), 1);

        db.reset_all().await.expect("reset");
        let default_settings = db.load_settings().await.unwrap();
        assert_eq!(default_settings, Settings::default());
        assert!(db.list_addons().await.unwrap().is_empty());
        assert!(db.library_list(None).await.unwrap().is_empty());
        assert!(db.watched_list(10).await.unwrap().is_empty());
        assert!(db.progress_list(10).await.unwrap().is_empty());
        assert!(db.history_list(10).await.unwrap().is_empty());

        db.pool().close().await;
        let _ = std::fs::remove_file(&path);
    }
}
