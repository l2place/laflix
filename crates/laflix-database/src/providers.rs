use laflix_core::{LaflixError, ProviderKind, ProviderRecord, Result};
use sqlx::Row;

use crate::{map_sqlx, now, Database};

fn kind_str(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::DirectUrl => "directUrl",
        ProviderKind::LocalLibrary => "localLibrary",
    }
}

pub fn kind_from_str(raw: &str) -> Result<ProviderKind> {
    match raw {
        "directUrl" | "direct_url" => Ok(ProviderKind::DirectUrl),
        "localLibrary" | "local_library" => Ok(ProviderKind::LocalLibrary),
        other => Err(LaflixError::Database(format!("unknown provider kind '{other}'"))),
    }
}

fn row_to_provider(row: &sqlx::sqlite::SqliteRow) -> Result<ProviderRecord> {
    let kind_raw: String = row.try_get("kind").map_err(map_sqlx)?;
    let config_raw: String = row.try_get("config_json").map_err(map_sqlx)?;
    Ok(ProviderRecord {
        id: row.try_get("id").map_err(map_sqlx)?,
        kind: kind_from_str(&kind_raw)?,
        name: row.try_get("name").map_err(map_sqlx)?,
        config: serde_json::from_str(&config_raw).unwrap_or_else(|_| serde_json::json!({})),
        enabled: row.try_get::<i64, _>("enabled").map_err(map_sqlx)? != 0,
        priority: row.try_get::<i32, _>("priority").map_err(map_sqlx)?,
        created_at: crate::parse_ts(&row.try_get::<String, _>("created_at").map_err(map_sqlx)?),
    })
}

impl Database {
    pub async fn list_providers(&self) -> Result<Vec<ProviderRecord>> {
        let rows = sqlx::query("SELECT * FROM providers ORDER BY priority DESC, name COLLATE NOCASE ASC")
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx)?;
        rows.iter().map(row_to_provider).collect()
    }

    pub async fn get_provider(&self, id: &str) -> Result<Option<ProviderRecord>> {
        let row = sqlx::query("SELECT * FROM providers WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx)?;
        row.as_ref().map(row_to_provider).transpose()
    }

    pub async fn upsert_provider(&self, provider: &ProviderRecord) -> Result<()> {
        let config_json = serde_json::to_string(&provider.config)
            .map_err(|e| LaflixError::Database(format!("serialize provider config: {e}")))?;
        sqlx::query(
            "INSERT INTO providers (id, kind, name, config_json, enabled, priority, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                kind = excluded.kind, name = excluded.name, config_json = excluded.config_json,
                enabled = excluded.enabled, priority = excluded.priority",
        )
        .bind(&provider.id)
        .bind(kind_str(provider.kind))
        .bind(&provider.name)
        .bind(config_json)
        .bind(provider.enabled as i64)
        .bind(provider.priority)
        .bind(provider.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(())
    }

    /// Insert a new provider, generating an id if `provider.id` is empty.
    pub async fn create_provider(&self, provider: &ProviderRecord) -> Result<ProviderRecord> {
        let mut record = provider.clone();
        if record.id.trim().is_empty() {
            record.id = format!("prov_{}", uuid::Uuid::new_v4().simple());
        }
        if record.created_at.timestamp() == 0 {
            record.created_at = now();
        }
        self.upsert_provider(&record).await?;
        Ok(record)
    }

    pub async fn delete_provider(&self, id: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM providers WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(res.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn provider_crud() {
        let db = Database::connect_memory().await.unwrap();
        let record = ProviderRecord {
            id: String::new(),
            kind: ProviderKind::DirectUrl,
            name: "My archive".into(),
            config: serde_json::json!({"urlTemplate": "https://cdn.example.test/{id}.mp4"}),
            enabled: true,
            priority: 5,
            created_at: Default::default(),
        };
        let created = db.create_provider(&record).await.unwrap();
        assert!(created.id.starts_with("prov_"));
        let list = db.list_providers().await.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].priority, 5);
        assert!(db.delete_provider(&created.id).await.unwrap());
        assert!(db.list_providers().await.unwrap().is_empty());
    }
}
