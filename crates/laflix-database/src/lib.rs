//! SQLite persistence for LAFLIX built on SQLx.
//!
//! One `Database` wraps a connection pool; every repository method lives in an
//! `impl Database` block across submodules. Schema changes go through the
//! `migrations/` directory at the repository root.

mod addons;
mod backup;
mod cache;
mod collections;
mod library;
mod providers;
mod settings;

pub use library::{progress_as_summary, EnrichmentMaps, HistoryInput};

use std::path::Path;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use laflix_core::config::sqlite_url;
use laflix_core::{LaflixError, Result};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;

pub const DEFAULT_PROFILE_ID: &str = "default";

pub struct Database {
    pool: SqlitePool,
}

impl Database {
    /// Open (creating if missing) the SQLite database at `path` and run pending
    /// migrations. WAL mode keeps readers from blocking playback-progress writes.
    pub async fn connect(path: &Path) -> Result<Self> {
        let url = sqlite_url(path);
        let opts = SqliteConnectOptions::from_str(&url)
            .map_err(|e| LaflixError::Database(format!("invalid sqlite url: {e}")))?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(std::time::Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .min_connections(1)
            .connect_with(opts)
            .await
            .map_err(map_sqlx)?;
        let db = Self { pool };
        db.migrate().await?;
        Ok(db)
    }

    /// In-memory database for tests; single connection so all queries see it.
    pub async fn connect_memory() -> Result<Self> {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .map_err(|e| LaflixError::Database(e.to_string()))?
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .map_err(map_sqlx)?;
        let db = Self { pool };
        db.migrate().await?;
        Ok(db)
    }

    async fn migrate(&self) -> Result<()> {
        sqlx::migrate!("../../migrations")
            .run(&self.pool)
            .await
            .map_err(|e| LaflixError::Database(format!("migration failed: {e}")))?;
        Ok(())
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }
}

pub(crate) fn map_sqlx(err: sqlx::Error) -> LaflixError {
    LaflixError::Database(err.to_string())
}

pub(crate) fn now() -> DateTime<Utc> {
    Utc::now()
}

/// Parse a stored RFC 3339 timestamp, falling back to the epoch so one corrupt
/// row never takes down a whole listing.
pub(crate) fn parse_ts(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| DateTime::<Utc>::from_timestamp(0, 0).unwrap_or_else(Utc::now))
}

pub(crate) fn parse_ts_opt(raw: Option<String>) -> Option<DateTime<Utc>> {
    raw.map(|s| parse_ts(&s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migrations_seed_default_profile_and_are_idempotent() {
        let db = Database::connect_memory().await.unwrap();
        let name: String = sqlx::query_scalar("SELECT name FROM profiles WHERE id = 'default'")
            .fetch_one(db.pool())
            .await
            .unwrap();
        assert_eq!(name, "Default");
        // Running migrations twice must not fail.
        db.migrate().await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM profiles")
            .fetch_one(db.pool())
            .await
            .unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn file_database_roundtrip() {
        let dir = std::env::temp_dir().join(format!("laflix-db-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.db");
        {
            let db = Database::connect(&path).await.unwrap();
            db.set_setting("hello", &serde_json::json!({"a": 1})).await.unwrap();
            db.close().await;
        }
        {
            let db = Database::connect(&path).await.unwrap();
            let v = db.get_setting("hello").await.unwrap().unwrap();
            assert_eq!(v, serde_json::json!({"a": 1}));
            db.close().await;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
