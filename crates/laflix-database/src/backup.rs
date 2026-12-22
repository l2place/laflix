use std::path::Path;

use chrono::Utc;
use laflix_core::config::AppPaths;
use laflix_core::{
    BackupCollection, BackupPayload, BackupProgressRow, LaflixError, MediaRefRequest, ProgressUpdateRequest,
    Result, StorageReport,
};

use crate::{map_sqlx, Database, DEFAULT_PROFILE_ID};

const BACKUP_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub watchlist: u32,
    pub favorites: u32,
    pub progress: u32,
    pub collections: u32,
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
        if payload.watchlist.len() + payload.favorites.len() + payload.progress.len() + payload.collections.len() > 50_000 {
            return Err(LaflixError::Validation("backup is too large".into()));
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
        assert_eq!(first, ImportSummary { watchlist: 1, favorites: 0, progress: 1, collections: 1 });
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
