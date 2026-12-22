use std::path::Path;

use chrono::Utc;
use laflix_core::config::AppPaths;
use laflix_core::{
    BackupCollection, BackupHistoryRow, BackupPayload, BackupProgressRow, BackupSearchRow, LaflixError,
    MediaRefRequest, ProgressUpdateRequest, Result, StorageReport,
};

use crate::{map_sqlx, Database, DEFAULT_PROFILE_ID};

const BACKUP_VERSION: u32 = 2;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub watchlist: u32,
    pub favorites: u32,
    pub progress: u32,
    pub collections: u32,
    pub watch_history: u32,
    pub search_history: u32,
    pub addons: u32,
}

/// Recursively sum file sizes under `dir`, capped at 50k entries so a huge
/// directory cannot stall the settings panel.
fn dir_size(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut budget = 50_000usize;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else { continue };
        for entry in entries.flatten() {
            if budget == 0 {
                return total;
            }
            budget -= 1;
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

fn file_len(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

impl Database {
    pub async fn export_backup(&self) -> Result<BackupPayload> {
        let watchlist_rows = self.list_watchlist().await?;
        let favorite_rows = self.list_favorites().await?;
        let progress_rows = self.list_progress_all(100_000).await?;
        let collections = self.list_collections().await?;
        let history_rows = self.list_history(1000).await?;
        let search_rows = self.list_search_history(50).await?;
        let addons = self.list_addons().await?;

        let to_ref = |s: &laflix_core::MediaSummary| MediaRefRequest {
            media_id: s.id.clone(),
            media_type: s.media_type.as_str().to_string(),
            name: Some(s.name.clone()),
            poster: s.poster.clone(),
            year: s.year.clone(),
            addon_id: s.addon_id.clone(),
        };

        Ok(BackupPayload {
            version: BACKUP_VERSION,
            exported_at: Utc::now(),
            watchlist: watchlist_rows.iter().map(to_ref).collect(),
            favorites: favorite_rows.iter().map(to_ref).collect(),
            progress: progress_rows
                .iter()
                .map(|p| BackupProgressRow {
                    media_id: p.media_id.clone(),
                    media_type: p.media_type.clone(),
                    title: p.title.clone(),
                    poster: p.poster.clone(),
                    year: p.year.clone(),
                    episode_id: p.episode_id.clone(),
                    season: p.season,
                    episode: p.episode,
                    episode_title: p.episode_title.clone(),
                    position_seconds: p.position_seconds,
                    duration_seconds: p.duration_seconds,
                    completed: p.completed,
                })
                .collect(),
            collections: collections
                .iter()
                .map(|c| BackupCollection {
                    name: c.name.clone(),
                    description: c.description.clone(),
                    items: c.items.iter().map(to_ref).collect(),
                })
                .collect(),
            watch_history: history_rows
                .iter()
                .map(|h| BackupHistoryRow {
                    media_id: h.media_id.clone(),
                    media_type: h.media_type.clone(),
                    title: h.title.clone(),
                    poster: h.poster.clone(),
                    episode_id: h.episode_id.clone(),
                    season: h.season,
                    episode: h.episode,
                    episode_title: h.episode_title.clone(),
                    watched_at: h.watched_at,
                    duration_seconds: h.duration_seconds,
                    completed: h.completed,
                })
                .collect(),
            search_history: search_rows
                .iter()
                .map(|s| BackupSearchRow {
                    query: s.query.clone(),
                    searched_at: s.searched_at,
                })
                .collect(),
            addons,
            // Providers carry device-sealed header values; the API route
            // decrypts them into the export and seals them again on import.
            providers: Vec::new(),
            settings: self.get_setting(crate::settings::SETTING_APP).await?,
        })
    }

    /// Merge a backup into the local library. Existing rows are updated in
    /// place; nothing is deleted. Collections are matched by name (existing
    /// names get the missing items appended) so re-importing is idempotent.
    pub async fn import_backup(&self, payload: &BackupPayload) -> Result<ImportSummary> {
        if payload.version == 0 || payload.version > BACKUP_VERSION {
            return Err(LaflixError::Validation(format!(
                "unsupported backup version {} (this build reads version {BACKUP_VERSION})",
                payload.version
            )));
        }
        let total_rows = payload.watchlist.len()
            + payload.favorites.len()
            + payload.progress.len()
            + payload.collections.len()
            + payload.watch_history.len()
            + payload.search_history.len()
            + payload.addons.len()
            + payload.providers.len();
        if total_rows > 100_000 {
            return Err(LaflixError::Validation("backup is too large".into()));
        }
        if payload.addons.len() > 500 {
            return Err(LaflixError::Validation("backup contains too many add-ons".into()));
        }
        // Validate every section before writing anything so a malformed entry
        // cannot leave a partially imported library behind.
        let validate_ref = |item: &MediaRefRequest, section: &str| -> Result<()> {
            if item.media_id.trim().is_empty() || item.media_type.trim().is_empty() {
                return Err(LaflixError::Validation(format!(
                    "backup contains a {section} entry without a media id or type"
                )));
            }
            Ok(())
        };
        for item in &payload.watchlist {
            validate_ref(item, "watchlist")?;
        }
        for item in &payload.favorites {
            validate_ref(item, "favorites")?;
        }
        for c in &payload.collections {
            for item in &c.items {
                validate_ref(item, "collection")?;
            }
        }
        for p in &payload.progress {
            if p.media_id.trim().is_empty() || p.media_type.trim().is_empty() {
                return Err(LaflixError::Validation(
                    "backup contains a progress row without a media id or type".into(),
                ));
            }
            if !p.position_seconds.is_finite()
                || p.position_seconds < 0.0
                || !p.duration_seconds.is_finite()
                || p.duration_seconds < 0.0
            {
                return Err(LaflixError::Validation(
                    "backup contains progress with an invalid position or duration".into(),
                ));
            }
        }
        for h in &payload.watch_history {
            if h.media_id.trim().is_empty() || h.media_type.trim().is_empty() {
                return Err(LaflixError::Validation(
                    "backup contains a history row without a media id or type".into(),
                ));
            }
        }
        for addon in &payload.addons {
            if addon.id.trim().is_empty() || addon.manifest_url.trim().is_empty() {
                return Err(LaflixError::Validation(
                    "backup contains an add-on without an id or manifest URL".into(),
                ));
            }
        }
        let mut summary = ImportSummary::default();
        for item in &payload.watchlist {
            self.add_to_watchlist(item).await?;
            summary.watchlist += 1;
        }
        for item in &payload.favorites {
            self.add_to_favorites(item).await?;
            summary.favorites += 1;
        }
        for p in &payload.progress {
            self.upsert_progress(&ProgressUpdateRequest {
                media_id: p.media_id.clone(),
                media_type: p.media_type.clone(),
                title: Some(p.title.clone()),
                poster: p.poster.clone(),
                year: p.year.clone(),
                addon_id: None,
                episode_id: p.episode_id.clone(),
                season: p.season,
                episode: p.episode,
                episode_title: p.episode_title.clone(),
                position_seconds: p.position_seconds,
                duration_seconds: p.duration_seconds,
                completed: Some(p.completed),
            })
            .await?;
            summary.progress += 1;
        }
        let existing = self.list_collections().await?;
        for c in &payload.collections {
            let name: String = c.name.trim().chars().take(80).collect();
            if name.is_empty() {
                continue;
            }
            let collection = match existing.iter().find(|e| e.name.eq_ignore_ascii_case(&name)) {
                Some(found) => found.clone(),
                None => {
                    self.create_collection(&laflix_core::CreateCollectionRequest {
                        name,
                        description: c.description.clone(),
                    })
                    .await?
                }
            };
            summary.collections += 1;
            for item in &c.items {
                self.add_to_collection(
                    &collection.id,
                    &laflix_core::CollectionItemRequest {
                        media_id: item.media_id.clone(),
                        media_type: item.media_type.clone(),
                        name: item.name.clone(),
                        poster: item.poster.clone(),
                        year: item.year.clone(),
                        addon_id: item.addon_id.clone(),
                    },
                )
                .await?;
            }
        }

        // Watch history: preserve original timestamps and skip rows already
        // present (same media + episode + watched_at) so re-importing the same
        // file is idempotent instead of duplicating entries.
        for h in &payload.watch_history {
            let res = sqlx::query(
                "INSERT INTO watch_history
                    (profile_id, media_id, media_type, title, poster, episode_id, season, episode,
                     episode_title, watched_at, duration_seconds, completed)
                 SELECT ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?
                 WHERE NOT EXISTS (
                    SELECT 1 FROM watch_history
                    WHERE profile_id = ? AND media_id = ? AND media_type = ? AND watched_at = ?
                      AND COALESCE(episode_id, '') = COALESCE(?, '')
                 )",
            )
            .bind(DEFAULT_PROFILE_ID)
            .bind(&h.media_id)
            .bind(&h.media_type)
            .bind(&h.title)
            .bind(&h.poster)
            .bind(&h.episode_id)
            .bind(h.season.map(|v| v as i64))
            .bind(h.episode.map(|v| v as i64))
            .bind(&h.episode_title)
            .bind(h.watched_at.to_rfc3339())
            .bind(h.duration_seconds)
            .bind(h.completed as i64)
            .bind(DEFAULT_PROFILE_ID)
            .bind(&h.media_id)
            .bind(&h.media_type)
            .bind(h.watched_at.to_rfc3339())
            .bind(&h.episode_id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
            if res.rows_affected() > 0 {
                summary.watch_history += 1;
            }
        }
        sqlx::query(
            "DELETE FROM watch_history WHERE profile_id = ? AND id NOT IN (
                SELECT id FROM watch_history WHERE profile_id = ? ORDER BY watched_at DESC, id DESC LIMIT 1000
             )",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(DEFAULT_PROFILE_ID)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;

        // Search history: keep the most recent timestamp per query.
        for entry in &payload.search_history {
            let query: String = entry.query.trim().chars().take(200).collect();
            if query.is_empty() {
                continue;
            }
            let res = sqlx::query(
                "INSERT INTO search_history (profile_id, query, searched_at) VALUES (?, ?, ?)
                 ON CONFLICT(profile_id, query) DO UPDATE SET
                    searched_at = excluded.searched_at
                 WHERE excluded.searched_at > search_history.searched_at",
            )
            .bind(DEFAULT_PROFILE_ID)
            .bind(&query)
            .bind(entry.searched_at.to_rfc3339())
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
            if res.rows_affected() > 0 {
                summary.search_history += 1;
            }
        }
        sqlx::query(
            "DELETE FROM search_history WHERE profile_id = ? AND query NOT IN (
                SELECT query FROM search_history WHERE profile_id = ? ORDER BY searched_at DESC LIMIT 50
             )",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(DEFAULT_PROFILE_ID)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;

        // Add-ons are restored from the manifest snapshot embedded in the
        // backup, so a new device does not need to refetch them to list them.
        for addon in &payload.addons {
            self.upsert_addon(addon).await?;
            summary.addons += 1;
        }
        Ok(summary)
    }

    pub async fn storage_report(&self, paths: &AppPaths) -> Result<StorageReport> {
        let db_bytes = file_len(&paths.db_path)
            + file_len(&Path::new(&format!("{}-wal", paths.db_path.to_string_lossy())))
            + file_len(&Path::new(&format!("{}-shm", paths.db_path.to_string_lossy())));
        let (entries, cache_bytes) = self.cache_stats().await.unwrap_or((0, 0));
        Ok(StorageReport {
            data_dir: paths.data_dir.to_string_lossy().to_string(),
            cache_dir: paths.cache_dir.to_string_lossy().to_string(),
            download_dir: paths.download_dir.to_string_lossy().to_string(),
            database_bytes: db_bytes,
            cache_bytes: dir_size(&paths.cache_dir),
            downloads_bytes: dir_size(&paths.download_dir),
            subtitle_cache_bytes: dir_size(&paths.subtitles_dir),
            metadata_cache_entries: entries,
            metadata_cache_bytes: cache_bytes,
        })
    }

    /// Wipe user-state tables (history, progress, search history) while keeping
    /// library organization (watchlist/favorites/collections) and add-ons.
    pub async fn clear_viewing_activity(&self) -> Result<()> {
        for table in ["watch_history", "playback_progress", "search_history"] {
            let sql = format!("DELETE FROM {table} WHERE profile_id = ?");
            sqlx::query(&sql)
                .bind(DEFAULT_PROFILE_ID)
                .execute(&self.pool)
                .await
                .map_err(map_sqlx)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn backup_roundtrip_is_idempotent() {
        let source = Database::connect_memory().await.unwrap();
        source
            .add_to_watchlist(&MediaRefRequest {
                media_id: "tt0816692".into(),
                media_type: "movie".into(),
                name: Some("Interstellar".into()),
                poster: Some("p".into()),
                year: Some("2014".into()),
                addon_id: None,
            })
            .await
            .unwrap();
        source
            .upsert_progress(&ProgressUpdateRequest {
                media_id: "tt0816692".into(),
                media_type: "movie".into(),
                title: Some("Interstellar".into()),
                poster: None,
                year: None,
                addon_id: None,
                episode_id: None,
                season: None,
                episode: None,
                episode_title: None,
                position_seconds: 500.0,
                duration_seconds: 6000.0,
                completed: Some(false),
            })
            .await
            .unwrap();
        let col = source
            .create_collection(&laflix_core::CreateCollectionRequest { name: "Favorites".into(), description: None })
            .await
            .unwrap();
        source
            .add_to_collection(
                &col.id,
                &laflix_core::CollectionItemRequest {
                    media_id: "tt0816692".into(),
                    media_type: "movie".into(),
                    name: Some("Interstellar".into()),
                    poster: None,
                    year: None,
                    addon_id: None,
                },
            )
            .await
            .unwrap();

        let backup = source.export_backup().await.unwrap();
        assert_eq!(backup.watchlist.len(), 1);
        assert_eq!(backup.progress.len(), 1);
        assert_eq!(backup.collections.len(), 1);

        let target = Database::connect_memory().await.unwrap();
        let first = target.import_backup(&backup).await.unwrap();
        assert_eq!(
            first,
            ImportSummary {
                watchlist: 1,
                favorites: 0,
                progress: 1,
                collections: 1,
                watch_history: 0,
                search_history: 0,
                addons: 0
            }
        );
        let second = target.import_backup(&backup).await.unwrap();
        assert_eq!(second.collections, 1);
        assert_eq!(target.list_collections().await.unwrap().len(), 1);
        assert_eq!(target.list_collections().await.unwrap()[0].items.len(), 1);
        assert_eq!(target.list_history(10).await.unwrap().len(), 0);

        let mut bad = backup.clone();
        bad.version = 99;
        assert!(target.import_backup(&bad).await.is_err());
    }
}
