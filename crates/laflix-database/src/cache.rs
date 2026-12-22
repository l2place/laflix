use chrono::{Duration, Utc};
use laflix_core::{LaflixError, Result};
use serde_json::Value;

use crate::{map_sqlx, now, Database};

impl Database {
    /// Fetch a cached metadata value if present and not expired.
    pub async fn cache_get(&self, key: &str) -> Result<Option<Value>> {
        let row = sqlx::query("SELECT value_json, expires_at FROM cache_metadata WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx)?;
        let Some(row) = row else { return Ok(None) };
        let expires_raw: String = sqlx::Row::try_get(&row, "expires_at").map_err(map_sqlx)?;
        let expires_at = crate::parse_ts(&expires_raw);
        if expires_at <= Utc::now() {
            let _ = sqlx::query("DELETE FROM cache_metadata WHERE key = ?")
                .bind(key)
                .execute(&self.pool)
                .await;
            return Ok(None);
        }
        let raw: String = sqlx::Row::try_get(&row, "value_json").map_err(map_sqlx)?;
        match serde_json::from_str(&raw) {
            Ok(value) => Ok(Some(value)),
            Err(_) => Ok(None),
        }
    }

    pub async fn cache_put(&self, key: &str, value: &Value, ttl_secs: i64) -> Result<()> {
        let raw = serde_json::to_string(value)
            .map_err(|e| LaflixError::Database(format!("serialize cache value: {e}")))?;
        let now = now();
        let expires = now + Duration::seconds(ttl_secs.max(1));
        sqlx::query(
            "INSERT INTO cache_metadata (key, value_json, expires_at, created_at, size_bytes)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, expires_at = excluded.expires_at,
                created_at = excluded.created_at, size_bytes = excluded.size_bytes",
        )
        .bind(key)
        .bind(&raw)
        .bind(expires.to_rfc3339())
        .bind(now.to_rfc3339())
        .bind(raw.len() as i64)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(())
    }

    /// Delete every cached entry; returns how many rows were removed.
    pub async fn cache_clear(&self) -> Result<u64> {
        let res = sqlx::query("DELETE FROM cache_metadata")
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(res.rows_affected())
    }

    /// Remove expired entries; returns number removed.
    pub async fn cache_prune_expired(&self) -> Result<u64> {
        let res = sqlx::query("DELETE FROM cache_metadata WHERE expires_at <= ?")
            .bind(now().to_rfc3339())
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(res.rows_affected())
    }

    /// (entry count, total bytes) for the metadata cache.
    pub async fn cache_stats(&self) -> Result<(u64, u64)> {
        let row = sqlx::query(
            "SELECT COUNT(*) AS n, COALESCE(SUM(size_bytes), 0) AS bytes FROM cache_metadata WHERE expires_at > ?",
        )
        .bind(now().to_rfc3339())
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx)?;
        let n: i64 = sqlx::Row::try_get(&row, "n").map_err(map_sqlx)?;
        let bytes: i64 = sqlx::Row::try_get(&row, "bytes").map_err(map_sqlx)?;
        Ok((n.max(0) as u64, bytes.max(0) as u64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn cache_respects_ttl_and_clears() {
        let db = Database::connect_memory().await.unwrap();
        db.cache_put("a", &json!({"x": 1}), 60).await.unwrap();
        db.cache_put("b", &json!({"x": 2}), -5).await.unwrap();
        assert_eq!(db.cache_get("a").await.unwrap(), Some(json!({"x": 1})));
        // cache_put clamps ttl to >= 1s, so a negative ttl is still briefly valid; force expiry manually.
        sqlx::query("UPDATE cache_metadata SET expires_at = ? WHERE key = 'b'")
            .bind((Utc::now() - Duration::seconds(10)).to_rfc3339())
            .execute(db.pool())
            .await
            .unwrap();
        assert_eq!(db.cache_get("b").await.unwrap(), None);
        let (n, bytes) = db.cache_stats().await.unwrap();
        assert_eq!(n, 1);
        assert!(bytes > 0);
        assert_eq!(db.cache_clear().await.unwrap(), 1);
        assert_eq!(db.cache_stats().await.unwrap(), (0, 0));
    }
}
