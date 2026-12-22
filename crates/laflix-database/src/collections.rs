use chrono::{DateTime, Utc};
use laflix_core::{
    Collection, CollectionItemRequest, CreateCollectionRequest, LaflixError, MediaSummary, MediaType,
    Result, UpdateCollectionRequest,
};
use sqlx::Row;

use crate::{map_sqlx, now, parse_ts, Database, DEFAULT_PROFILE_ID};

fn row_to_collection_meta(row: &sqlx::sqlite::SqliteRow) -> Result<(String, String, Option<String>, DateTime<Utc>, DateTime<Utc>)> {
    Ok((
        row.try_get("id").map_err(map_sqlx)?,
        row.try_get("name").map_err(map_sqlx)?,
        row.try_get("description").map_err(map_sqlx)?,
        parse_ts(&row.try_get::<String, _>("created_at").map_err(map_sqlx)?),
        parse_ts(&row.try_get::<String, _>("updated_at").map_err(map_sqlx)?),
    ))
}

fn row_to_item(row: &sqlx::sqlite::SqliteRow) -> Result<MediaSummary> {
    let mut s = MediaSummary::new(
        row.try_get::<String, _>("media_id").map_err(map_sqlx)?,
        MediaType::parse(&row.try_get::<String, _>("media_type").map_err(map_sqlx)?),
        row.try_get::<String, _>("name").map_err(map_sqlx)?,
    );
    s.poster = row.try_get("poster").map_err(map_sqlx)?;
    let year: Option<String> = row.try_get("year").map_err(map_sqlx)?;
    s.year = year.clone();
    s.release_info = year;
    s.addon_id = row.try_get("addon_id").map_err(map_sqlx)?;
    Ok(s)
}

fn validate_name(name: &str) -> Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(LaflixError::InvalidInput("collection name cannot be empty".into()));
    }
    if trimmed.chars().count() > 80 {
        return Err(LaflixError::Validation("collection name is too long (max 80 characters)".into()));
    }
    Ok(trimmed.to_string())
}

fn validate_description(description: &Option<String>) -> Result<Option<String>> {
    match description {
        Some(d) if d.chars().count() > 400 => {
            Err(LaflixError::Validation("description is too long (max 400 characters)".into()))
        }
        Some(d) => {
            let trimmed = d.trim();
            Ok(if trimmed.is_empty() { None } else { Some(trimmed.to_string()) })
        }
        None => Ok(None),
    }
}

impl Database {
    pub async fn list_collections(&self) -> Result<Vec<Collection>> {
        let rows = sqlx::query("SELECT * FROM collections WHERE profile_id = ? ORDER BY updated_at DESC")
            .bind(DEFAULT_PROFILE_ID)
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx)?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            let (id, name, description, created_at, updated_at) = row_to_collection_meta(row)?;
            let items = self.collection_items(&id).await?;
            out.push(Collection { id, name, description, created_at, updated_at, items });
        }
        Ok(out)
    }

    pub async fn get_collection(&self, id: &str) -> Result<Option<Collection>> {
        let row = sqlx::query("SELECT * FROM collections WHERE profile_id = ? AND id = ?")
            .bind(DEFAULT_PROFILE_ID)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx)?;
        let Some(row) = row else { return Ok(None) };
        let (id, name, description, created_at, updated_at) = row_to_collection_meta(&row)?;
        let items = self.collection_items(&id).await?;
        Ok(Some(Collection { id, name, description, created_at, updated_at, items }))
    }

    async fn collection_items(&self, collection_id: &str) -> Result<Vec<MediaSummary>> {
        let rows = sqlx::query(
            "SELECT * FROM collection_items WHERE collection_id = ? ORDER BY position ASC, added_at ASC",
        )
        .bind(collection_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;
        rows.iter().map(row_to_item).collect()
    }

    pub async fn create_collection(&self, req: &CreateCollectionRequest) -> Result<Collection> {
        let name = validate_name(&req.name)?;
        let description = validate_description(&req.description)?;
        let id = format!("col_{}", uuid::Uuid::new_v4().simple());
        let ts = now();
        sqlx::query(
            "INSERT INTO collections (id, profile_id, name, description, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(DEFAULT_PROFILE_ID)
        .bind(&name)
        .bind(&description)
        .bind(ts.to_rfc3339())
        .bind(ts.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(Collection {
            id,
            name,
            description,
            created_at: ts,
            updated_at: ts,
            items: Vec::new(),
        })
    }

    pub async fn update_collection(&self, id: &str, req: &UpdateCollectionRequest) -> Result<Collection> {
        let existing = self
            .get_collection(id)
            .await?
            .ok_or_else(|| LaflixError::NotFound(format!("collection {id}")))?;
        let name = match &req.name {
            Some(n) => validate_name(n)?,
            None => existing.name.clone(),
        };
        let description = match &req.description {
            Some(d) => validate_description(&Some(d.clone()))?,
            None => existing.description.clone(),
        };
        let ts = now();
        sqlx::query("UPDATE collections SET name = ?, description = ?, updated_at = ? WHERE id = ? AND profile_id = ?")
            .bind(&name)
            .bind(&description)
            .bind(ts.to_rfc3339())
            .bind(id)
            .bind(DEFAULT_PROFILE_ID)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(Collection { id: existing.id, name, description, created_at: existing.created_at, updated_at: ts, items: existing.items })
    }

    pub async fn delete_collection(&self, id: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM collections WHERE id = ? AND profile_id = ?")
            .bind(id)
            .bind(DEFAULT_PROFILE_ID)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn add_to_collection(&self, collection_id: &str, item: &CollectionItemRequest) -> Result<()> {
        let exists: Option<i64> = sqlx::query_scalar("SELECT 1 FROM collections WHERE id = ? AND profile_id = ?")
            .bind(collection_id)
            .bind(DEFAULT_PROFILE_ID)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx)?;
        if exists.is_none() {
            return Err(LaflixError::NotFound(format!("collection {collection_id}")));
        }
        let next_pos: i64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM collection_items WHERE collection_id = ?",
        )
        .bind(collection_id)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx)?;
        let ts = now();
        sqlx::query(
            "INSERT INTO collection_items (collection_id, media_id, media_type, name, poster, year, addon_id, position, added_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(collection_id, media_id, media_type) DO UPDATE SET
                name = excluded.name, poster = excluded.poster, year = excluded.year, addon_id = excluded.addon_id",
        )
        .bind(collection_id)
        .bind(&item.media_id)
        .bind(&item.media_type)
        .bind(item.name.clone().unwrap_or_else(|| "Untitled".into()))
        .bind(&item.poster)
        .bind(&item.year)
        .bind(&item.addon_id)
        .bind(next_pos)
        .bind(ts.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        sqlx::query("UPDATE collections SET updated_at = ? WHERE id = ?")
            .bind(ts.to_rfc3339())
            .bind(collection_id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn remove_from_collection(&self, collection_id: &str, media_id: &str, media_type: &str) -> Result<bool> {
        let res = sqlx::query(
            "DELETE FROM collection_items WHERE collection_id = ? AND media_id = ? AND media_type = ?",
        )
        .bind(collection_id)
        .bind(media_id)
        .bind(media_type)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        if res.rows_affected() > 0 {
            sqlx::query("UPDATE collections SET updated_at = ? WHERE id = ?")
                .bind(now().to_rfc3339())
                .bind(collection_id)
                .execute(&self.pool)
                .await
                .map_err(map_sqlx)?;
        }
        Ok(res.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn collection_lifecycle() {
        let db = Database::connect_memory().await.unwrap();
        let col = db
            .create_collection(&CreateCollectionRequest { name: "  Nolan Night  ".into(), description: Some("".into()) })
            .await
            .unwrap();
        assert_eq!(col.name, "Nolan Night");
        assert!(col.description.is_none());

        let item = CollectionItemRequest {
            media_id: "tt0816692".into(),
            media_type: "movie".into(),
            name: Some("Interstellar".into()),
            poster: Some("https://img.test/p.jpg".into()),
            year: Some("2014".into()),
            addon_id: None,
        };
        db.add_to_collection(&col.id, &item).await.unwrap();
        db.add_to_collection(&col.id, &item).await.unwrap(); // idempotent
        let loaded = db.get_collection(&col.id).await.unwrap().unwrap();
        assert_eq!(loaded.items.len(), 1);
        assert_eq!(loaded.items[0].name, "Interstellar");

        let renamed = db
            .update_collection(&col.id, &UpdateCollectionRequest { name: Some("Sci-Fi Night".into()), description: None })
            .await
            .unwrap();
        assert_eq!(renamed.name, "Sci-Fi Night");
        assert_eq!(renamed.items.len(), 1);

        assert!(db.remove_from_collection(&col.id, "tt0816692", "movie").await.unwrap());
        assert!(!db.remove_from_collection(&col.id, "tt0816692", "movie").await.unwrap());
        assert!(db.delete_collection(&col.id).await.unwrap());
        assert_eq!(db.list_collections().await.unwrap().len(), 0);

        // Validation
        assert!(db.create_collection(&CreateCollectionRequest { name: "   ".into(), description: None }).await.is_err());
        let long = "x".repeat(81);
        assert!(db.create_collection(&CreateCollectionRequest { name: long, description: None }).await.is_err());
        // Adding to a missing collection is NotFound.
        let err = db.add_to_collection("col_missing", &item).await.unwrap_err();
        assert!(matches!(err, LaflixError::NotFound(_)));
    }
}
