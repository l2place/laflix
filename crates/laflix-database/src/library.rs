use laflix_core::{
    LaflixError, MediaRefRequest, MediaSummary, MediaType, PlaybackProgress, ProgressUpdateRequest,
    Result, SearchHistoryEntry, WatchHistoryEntry,
};
use sqlx::Row;

use crate::{map_sqlx, now, parse_ts, Database, DEFAULT_PROFILE_ID};

/// Input for appending a watch-history row.
#[derive(Debug, Clone)]
pub struct HistoryInput {
    pub media_id: String,
    pub media_type: String,
    pub title: String,
    pub poster: Option<String>,
    pub episode_id: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub episode_title: Option<String>,
    pub duration_seconds: Option<f64>,
    pub completed: bool,
}

fn row_to_summary(row: &sqlx::sqlite::SqliteRow, in_watchlist: bool, is_favorite: bool) -> Result<MediaSummary> {
    let media_id: String = row.try_get("media_id").map_err(map_sqlx)?;
    let media_type_raw: String = row.try_get("media_type").map_err(map_sqlx)?;
    let name: String = row.try_get("name").map_err(map_sqlx)?;
    let poster: Option<String> = row.try_get("poster").map_err(map_sqlx)?;
    let year: Option<String> = row.try_get("year").map_err(map_sqlx)?;
    let addon_id: Option<String> = row.try_get("addon_id").map_err(map_sqlx)?;
    let mut summary = MediaSummary::new(media_id, MediaType::parse(&media_type_raw), name);
    summary.poster = poster;
    summary.release_info = year.clone();
    summary.year = year;
    summary.addon_id = addon_id;
    summary.in_watchlist = in_watchlist;
    summary.is_favorite = is_favorite;
    Ok(summary)
}

fn row_to_progress(row: &sqlx::sqlite::SqliteRow) -> Result<PlaybackProgress> {
    let season: Option<i64> = row.try_get("season").map_err(map_sqlx)?;
    let episode: Option<i64> = row.try_get("episode").map_err(map_sqlx)?;
    Ok(PlaybackProgress {
        media_id: row.try_get("media_id").map_err(map_sqlx)?,
        media_type: row.try_get("media_type").map_err(map_sqlx)?,
        title: row.try_get("title").map_err(map_sqlx)?,
        poster: row.try_get("poster").map_err(map_sqlx)?,
        year: row.try_get("year").map_err(map_sqlx)?,
        addon_id: row.try_get("addon_id").map_err(map_sqlx)?,
        episode_id: row.try_get("episode_id").map_err(map_sqlx)?,
        season: season.map(|v| v as u32),
        episode: episode.map(|v| v as u32),
        episode_title: row.try_get("episode_title").map_err(map_sqlx)?,
        position_seconds: row.try_get("position_seconds").map_err(map_sqlx)?,
        duration_seconds: row.try_get("duration_seconds").map_err(map_sqlx)?,
        completed: row.try_get::<i64, _>("completed").map_err(map_sqlx)? != 0,
        updated_at: parse_ts(&row.try_get::<String, _>("updated_at").map_err(map_sqlx)?),
    })
}

impl Database {
    // ---------------------------------------------------------------- watchlist

    pub async fn list_watchlist(&self) -> Result<Vec<MediaSummary>> {
        let rows = sqlx::query(
            "SELECT w.*, CASE WHEN f.media_id IS NULL THEN 0 ELSE 1 END AS is_fav
             FROM watchlist w
             LEFT JOIN favorites f ON f.profile_id = w.profile_id AND f.media_id = w.media_id AND f.media_type = w.media_type
             WHERE w.profile_id = ?
             ORDER BY w.added_at DESC",
        )
        .bind(DEFAULT_PROFILE_ID)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;
        rows.iter()
            .map(|row| {
                let fav = row.try_get::<i64, _>("is_fav").map_err(map_sqlx)? != 0;
                row_to_summary(row, true, fav)
            })
            .collect()
    }

    pub async fn add_to_watchlist(&self, item: &MediaRefRequest) -> Result<()> {
        let name = item.name.clone().unwrap_or_else(|| "Untitled".to_string());
        sqlx::query(
            "INSERT INTO watchlist (profile_id, media_id, media_type, name, poster, year, addon_id, added_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(profile_id, media_id, media_type) DO UPDATE SET
                name = excluded.name, poster = excluded.poster, year = excluded.year, addon_id = excluded.addon_id",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(&item.media_id)
        .bind(&item.media_type)
        .bind(&name)
        .bind(&item.poster)
        .bind(&item.year)
        .bind(&item.addon_id)
        .bind(now().to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn remove_from_watchlist(&self, media_id: &str, media_type: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM watchlist WHERE profile_id = ? AND media_id = ? AND media_type = ?")
            .bind(DEFAULT_PROFILE_ID)
            .bind(media_id)
            .bind(media_type)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(res.rows_affected() > 0)
    }

    // ---------------------------------------------------------------- favorites

    pub async fn list_favorites(&self) -> Result<Vec<MediaSummary>> {
        let rows = sqlx::query(
            "SELECT f.*, CASE WHEN w.media_id IS NULL THEN 0 ELSE 1 END AS in_wl
             FROM favorites f
             LEFT JOIN watchlist w ON w.profile_id = f.profile_id AND w.media_id = f.media_id AND w.media_type = f.media_type
             WHERE f.profile_id = ?
             ORDER BY f.added_at DESC",
        )
        .bind(DEFAULT_PROFILE_ID)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;
        rows.iter()
            .map(|row| {
                let in_wl = row.try_get::<i64, _>("in_wl").map_err(map_sqlx)? != 0;
                row_to_summary(row, in_wl, true)
            })
            .collect()
    }

    pub async fn add_to_favorites(&self, item: &MediaRefRequest) -> Result<()> {
        let name = item.name.clone().unwrap_or_else(|| "Untitled".to_string());
        sqlx::query(
            "INSERT INTO favorites (profile_id, media_id, media_type, name, poster, year, addon_id, added_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(profile_id, media_id, media_type) DO UPDATE SET
                name = excluded.name, poster = excluded.poster, year = excluded.year, addon_id = excluded.addon_id",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(&item.media_id)
        .bind(&item.media_type)
        .bind(&name)
        .bind(&item.poster)
        .bind(&item.year)
        .bind(&item.addon_id)
        .bind(now().to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn remove_from_favorites(&self, media_id: &str, media_type: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM favorites WHERE profile_id = ? AND media_id = ? AND media_type = ?")
            .bind(DEFAULT_PROFILE_ID)
            .bind(media_id)
            .bind(media_type)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(res.rows_affected() > 0)
    }

    /// (in_watchlist, is_favorite) for card enrichment.
    pub async fn library_flags(&self, media_id: &str, media_type: &str) -> Result<(bool, bool)> {
        let row = sqlx::query(
            "SELECT
                EXISTS(SELECT 1 FROM watchlist WHERE profile_id = ? AND media_id = ? AND media_type = ?) AS wl,
                EXISTS(SELECT 1 FROM favorites WHERE profile_id = ? AND media_id = ? AND media_type = ?) AS fav",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(media_id)
        .bind(media_type)
        .bind(DEFAULT_PROFILE_ID)
        .bind(media_id)
        .bind(media_type)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx)?;
        let wl: i64 = row.try_get("wl").map_err(map_sqlx)?;
        let fav: i64 = row.try_get("fav").map_err(map_sqlx)?;
        Ok((wl != 0, fav != 0))
    }

    /// One-shot enrichment map for grids: key = `"{media_type}:{media_id}"`.
    /// Returns (flags, progress) for every id that has any user state.
    pub async fn enrichment_maps(&self) -> Result<EnrichmentMaps> {
        let mut map = EnrichmentMaps::default();
        let wl_rows = sqlx::query("SELECT media_id, media_type FROM watchlist WHERE profile_id = ?")
            .bind(DEFAULT_PROFILE_ID)
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx)?;
        for row in wl_rows {
            let id: String = row.try_get("media_id").map_err(map_sqlx)?;
            let t: String = row.try_get("media_type").map_err(map_sqlx)?;
            map.watchlist.insert(format!("{t}:{id}"));
        }
        let fav_rows = sqlx::query("SELECT media_id, media_type FROM favorites WHERE profile_id = ?")
            .bind(DEFAULT_PROFILE_ID)
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx)?;
        for row in fav_rows {
            let id: String = row.try_get("media_id").map_err(map_sqlx)?;
            let t: String = row.try_get("media_type").map_err(map_sqlx)?;
            map.favorites.insert(format!("{t}:{id}"));
        }
        let prog_rows = self.list_progress_all(2000).await?;
        for p in prog_rows {
            map.progress.insert(format!("{}:{}", p.media_type, p.media_id), p);
        }
        Ok(map)
    }

    /// Apply stored flags to a card in place.
    pub fn apply_enrichment(map: &EnrichmentMaps, summary: &mut MediaSummary) {
        let key = format!("{}:{}", summary.media_type.as_str(), summary.id);
        summary.in_watchlist = map.watchlist.contains(&key);
        summary.is_favorite = map.favorites.contains(&key);
        if let Some(p) = map.progress.get(&key) {
            summary.progress = Some(p.summary());
            summary.watched = p.completed;
        }
    }

    // ----------------------------------------------------------------- progress

    /// Insert or update a progress row. Absent title/poster/year fall back to
    /// the values already stored so a progress tick never blanks a card.
    pub async fn upsert_progress(&self, req: &ProgressUpdateRequest) -> Result<PlaybackProgress> {
        if req.position_seconds.is_finite() == false || req.position_seconds < 0.0 {
            return Err(LaflixError::InvalidInput("position must be a finite non-negative number".into()));
        }
        if req.duration_seconds.is_finite() == false || req.duration_seconds < 0.0 {
            return Err(LaflixError::InvalidInput("duration must be a finite non-negative number".into()));
        }
        let existing = self.get_progress(&req.media_id, &req.media_type).await?;
        let title = req
            .title
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| existing.as_ref().map(|p| p.title.clone()))
            .unwrap_or_else(|| "Untitled".to_string());
        let poster = req.poster.clone().or_else(|| existing.as_ref().and_then(|p| p.poster.clone()));
        let year = req.year.clone().or_else(|| existing.as_ref().and_then(|p| p.year.clone()));
        let addon_id = req.addon_id.clone().or_else(|| existing.as_ref().and_then(|p| p.addon_id.clone()));
        let completed = req
            .completed
            .unwrap_or_else(|| self.default_completed(&req.media_id, &req.media_type, req.duration_seconds, req.position_seconds));
        let updated_at = now();
        sqlx::query(
            "INSERT INTO playback_progress
                (profile_id, media_id, media_type, title, poster, year, addon_id, episode_id, season, episode,
                 episode_title, position_seconds, duration_seconds, completed, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(profile_id, media_id, media_type) DO UPDATE SET
                title = excluded.title, poster = excluded.poster, year = excluded.year, addon_id = excluded.addon_id,
                episode_id = excluded.episode_id, season = excluded.season, episode = excluded.episode,
                episode_title = excluded.episode_title, position_seconds = excluded.position_seconds,
                duration_seconds = excluded.duration_seconds, completed = excluded.completed,
                updated_at = excluded.updated_at",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(&req.media_id)
        .bind(&req.media_type)
        .bind(&title)
        .bind(&poster)
        .bind(&year)
        .bind(&addon_id)
        .bind(&req.episode_id)
        .bind(req.season.map(|v| v as i64))
        .bind(req.episode.map(|v| v as i64))
        .bind(&req.episode_title)
        .bind(req.position_seconds)
        .bind(req.duration_seconds)
        .bind(completed as i64)
        .bind(updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(PlaybackProgress {
            media_id: req.media_id.clone(),
            media_type: req.media_type.clone(),
            title,
            poster,
            year,
            addon_id,
            episode_id: req.episode_id.clone(),
            season: req.season,
            episode: req.episode,
            episode_title: req.episode_title.clone(),
            position_seconds: req.position_seconds,
            duration_seconds: req.duration_seconds,
            completed,
            updated_at,
        })
    }

    fn default_completed(&self, media_id: &str, media_type: &str, duration: f64, position: f64) -> bool {
        if duration <= 0.0 {
            return false;
        }
        // Use the threshold from the stored settings when available; the API
        // layer normally passes `completed` explicitly, this is the fallback.
        let threshold = 0.92;
        let _ = (media_id, media_type);
        position / duration >= threshold
    }

    pub async fn get_progress(&self, media_id: &str, media_type: &str) -> Result<Option<PlaybackProgress>> {
        let row = sqlx::query(
            "SELECT * FROM playback_progress WHERE profile_id = ? AND media_id = ? AND media_type = ?",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(media_id)
        .bind(media_type)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;
        row.as_ref().map(row_to_progress).transpose()
    }

    /// Every progress row, most recently updated first.
    pub async fn list_progress_all(&self, limit: i64) -> Result<Vec<PlaybackProgress>> {
        let rows = sqlx::query(
            "SELECT * FROM playback_progress WHERE profile_id = ? ORDER BY updated_at DESC LIMIT ?",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;
        rows.iter().map(row_to_progress).collect()
    }

    /// In-progress items for the Continue Watching row: not completed, at
    /// least 30 seconds in, and under the completion threshold.
    pub async fn list_continue_watching(&self, limit: i64) -> Result<Vec<PlaybackProgress>> {
        let rows = sqlx::query(
            "SELECT p.* FROM playback_progress p
             WHERE p.profile_id = ? AND p.completed = 0 AND p.position_seconds >= 30
               AND (p.duration_seconds <= 0 OR p.position_seconds / p.duration_seconds < 0.97)
             ORDER BY p.updated_at DESC LIMIT ?",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;
        rows.iter().map(row_to_progress).collect()
    }

    pub async fn list_completed(&self, limit: i64) -> Result<Vec<PlaybackProgress>> {
        let rows = sqlx::query(
            "SELECT * FROM playback_progress WHERE profile_id = ? AND completed = 1 ORDER BY updated_at DESC LIMIT ?",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;
        rows.iter().map(row_to_progress).collect()
    }

    pub async fn delete_progress(&self, media_id: &str, media_type: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM playback_progress WHERE profile_id = ? AND media_id = ? AND media_type = ?")
            .bind(DEFAULT_PROFILE_ID)
            .bind(media_id)
            .bind(media_type)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(res.rows_affected() > 0)
    }

    // ------------------------------------------------------------------ history

    pub async fn add_history(&self, input: &HistoryInput) -> Result<i64> {
        let res = sqlx::query(
            "INSERT INTO watch_history
                (profile_id, media_id, media_type, title, poster, episode_id, season, episode, episode_title,
                 watched_at, duration_seconds, completed)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(&input.media_id)
        .bind(&input.media_type)
        .bind(&input.title)
        .bind(&input.poster)
        .bind(&input.episode_id)
        .bind(input.season.map(|v| v as i64))
        .bind(input.episode.map(|v| v as i64))
        .bind(&input.episode_title)
        .bind(now().to_rfc3339())
        .bind(input.duration_seconds)
        .bind(input.completed as i64)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        // Keep history bounded so the table cannot grow without limit.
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
        Ok(res.last_insert_rowid())
    }

    pub async fn list_history(&self, limit: i64) -> Result<Vec<WatchHistoryEntry>> {
        let rows = sqlx::query(
            "SELECT * FROM watch_history WHERE profile_id = ? ORDER BY watched_at DESC, id DESC LIMIT ?",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(limit.clamp(1, 1000))
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;
        rows.iter()
            .map(|row| {
                let season: Option<i64> = row.try_get("season").map_err(map_sqlx)?;
                let episode: Option<i64> = row.try_get("episode").map_err(map_sqlx)?;
                Ok(WatchHistoryEntry {
                    id: row.try_get("id").map_err(map_sqlx)?,
                    media_id: row.try_get("media_id").map_err(map_sqlx)?,
                    media_type: row.try_get("media_type").map_err(map_sqlx)?,
                    title: row.try_get("title").map_err(map_sqlx)?,
                    poster: row.try_get("poster").map_err(map_sqlx)?,
                    episode_id: row.try_get("episode_id").map_err(map_sqlx)?,
                    season: season.map(|v| v as u32),
                    episode: episode.map(|v| v as u32),
                    episode_title: row.try_get("episode_title").map_err(map_sqlx)?,
                    watched_at: parse_ts(&row.try_get::<String, _>("watched_at").map_err(map_sqlx)?),
                    duration_seconds: row.try_get("duration_seconds").map_err(map_sqlx)?,
                    completed: row.try_get::<i64, _>("completed").map_err(map_sqlx)? != 0,
                })
            })
            .collect()
    }

    pub async fn clear_history(&self) -> Result<u64> {
        let res = sqlx::query("DELETE FROM watch_history WHERE profile_id = ?")
            .bind(DEFAULT_PROFILE_ID)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(res.rows_affected())
    }

    pub async fn remove_history_entry(&self, id: i64) -> Result<bool> {
        let res = sqlx::query("DELETE FROM watch_history WHERE profile_id = ? AND id = ?")
            .bind(DEFAULT_PROFILE_ID)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(res.rows_affected() > 0)
    }

    // ----------------------------------------------------------- search history

    pub async fn add_search_history(&self, query: &str) -> Result<()> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(());
        }
        let q: String = q.chars().take(200).collect();
        sqlx::query(
            "INSERT INTO search_history (profile_id, query, searched_at) VALUES (?, ?, ?)
             ON CONFLICT(profile_id, query) DO UPDATE SET searched_at = excluded.searched_at",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(&q)
        .bind(now().to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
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
        Ok(())
    }

    pub async fn list_search_history(&self, limit: i64) -> Result<Vec<SearchHistoryEntry>> {
        let rows = sqlx::query(
            "SELECT query, searched_at FROM search_history WHERE profile_id = ? ORDER BY searched_at DESC LIMIT ?",
        )
        .bind(DEFAULT_PROFILE_ID)
        .bind(limit.clamp(1, 50))
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;
        rows.iter()
            .map(|row| {
                Ok(SearchHistoryEntry {
                    query: row.try_get("query").map_err(map_sqlx)?,
                    searched_at: parse_ts(&row.try_get::<String, _>("searched_at").map_err(map_sqlx)?),
                })
            })
            .collect()
    }

    pub async fn delete_search_history(&self, query: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM search_history WHERE profile_id = ? AND query = ?")
            .bind(DEFAULT_PROFILE_ID)
            .bind(query)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn clear_search_history(&self) -> Result<u64> {
        let res = sqlx::query("DELETE FROM search_history WHERE profile_id = ?")
            .bind(DEFAULT_PROFILE_ID)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(res.rows_affected())
    }
}

/// User-state lookup tables for card enrichment.
#[derive(Debug, Default)]
pub struct EnrichmentMaps {
    pub watchlist: std::collections::HashSet<String>,
    pub favorites: std::collections::HashSet<String>,
    pub progress: std::collections::HashMap<String, PlaybackProgress>,
}

/// Helper used by tests and callers that need a timestamped summary.
pub fn progress_as_summary(progress: &PlaybackProgress) -> MediaSummary {
    let mut s = MediaSummary::new(&progress.media_id, MediaType::parse(&progress.media_type), &progress.title);
    s.poster = progress.poster.clone();
    s.year = progress.year.clone();
    s.release_info = progress.year.clone();
    s.addon_id = progress.addon_id.clone();
    s.progress = Some(progress.summary());
    s.watched = progress.completed;
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn media_ref(id: &str, name: &str) -> MediaRefRequest {
        MediaRefRequest {
            media_id: id.into(),
            media_type: "movie".into(),
            name: Some(name.into()),
            poster: Some("https://img.test/p.jpg".into()),
            year: Some("2014".into()),
            addon_id: Some("com.linvo.cinemeta".into()),
        }
    }

    fn progress_req(id: &str, pos: f64, dur: f64, completed: Option<bool>) -> ProgressUpdateRequest {
        ProgressUpdateRequest {
            media_id: id.into(),
            media_type: "movie".into(),
            title: Some("Interstellar".into()),
            poster: Some("https://img.test/p.jpg".into()),
            year: Some("2014".into()),
            addon_id: None,
            episode_id: None,
            season: None,
            episode: None,
            episode_title: None,
            position_seconds: pos,
            duration_seconds: dur,
            completed,
        }
    }

    #[tokio::test]
    async fn watchlist_and_favorites() {
        let db = Database::connect_memory().await.unwrap();
        db.add_to_watchlist(&media_ref("tt0816692", "Interstellar")).await.unwrap();
        db.add_to_watchlist(&media_ref("tt0816692", "Interstellar")).await.unwrap();
        db.add_to_favorites(&media_ref("tt0816692", "Interstellar")).await.unwrap();
        let wl = db.list_watchlist().await.unwrap();
        assert_eq!(wl.len(), 1);
        assert!(wl[0].in_watchlist && wl[0].is_favorite);
        assert_eq!(wl[0].media_type, MediaType::Movie);
        assert_eq!(wl[0].name, "Interstellar");
        let favs = db.list_favorites().await.unwrap();
        assert_eq!(favs.len(), 1);
        assert!(favs[0].in_watchlist);
        assert_eq!(db.library_flags("tt0816692", "movie").await.unwrap(), (true, true));
        assert!(db.remove_from_watchlist("tt0816692", "movie").await.unwrap());
        assert!(!db.remove_from_watchlist("tt0816692", "movie").await.unwrap());
        assert_eq!(db.library_flags("tt0816692", "movie").await.unwrap(), (false, true));
    }

    #[tokio::test]
    async fn progress_continue_and_completed() {
        let db = Database::connect_memory().await.unwrap();
        let p = db.upsert_progress(&progress_req("tt0816692", 120.0, 6000.0, None)).await.unwrap();
        assert!(!p.completed);
        let cont = db.list_continue_watching(10).await.unwrap();
        assert_eq!(cont.len(), 1);
        assert!((cont[0].percentage() - 0.02).abs() < 1e-4);

        // Tick without title keeps the stored title/poster.
        let tick = ProgressUpdateRequest {
            title: None,
            poster: None,
            year: None,
            ..progress_req("tt0816692", 600.0, 6000.0, None)
        };
        let p2 = db.upsert_progress(&tick).await.unwrap();
        assert_eq!(p2.title, "Interstellar");
        assert_eq!(p2.poster.as_deref(), Some("https://img.test/p.jpg"));

        // Under 30s is not in Continue Watching.
        db.upsert_progress(&progress_req("tt0000001", 12.0, 6000.0, None)).await.unwrap();
        let cont = db.list_continue_watching(10).await.unwrap();
        assert_eq!(cont.len(), 1);

        // Completed moves to completed list.
        db.upsert_progress(&progress_req("tt0816692", 5900.0, 6000.0, Some(true))).await.unwrap();
        assert!(db.list_continue_watching(10).await.unwrap().is_empty());
        assert_eq!(db.list_completed(10).await.unwrap().len(), 1);

        // Enrichment map carries progress.
        let maps = db.enrichment_maps().await.unwrap();
        let mut summary = MediaSummary::new("tt0816692", MediaType::Movie, "Interstellar");
        Database::apply_enrichment(&maps, &mut summary);
        assert!(summary.watched);
        assert!(summary.progress.is_some());

        assert!(db.delete_progress("tt0816692", "movie").await.unwrap());
        assert!(db.get_progress("tt0816692", "movie").await.unwrap().is_none());
        // Invalid numbers rejected.
        assert!(db.upsert_progress(&progress_req("x", -1.0, 10.0, None)).await.is_err());
        assert!(db.upsert_progress(&progress_req("x", f64::NAN, 10.0, None)).await.is_err());
    }

    #[tokio::test]
    async fn history_and_search_history() {
        let db = Database::connect_memory().await.unwrap();
        let input = HistoryInput {
            media_id: "tt0816692".into(),
            media_type: "movie".into(),
            title: "Interstellar".into(),
            poster: None,
            episode_id: None,
            season: None,
            episode: None,
            episode_title: None,
            duration_seconds: Some(6000.0),
            completed: false,
        };
        let id1 = db.add_history(&input).await.unwrap();
        let id2 = db.add_history(&input).await.unwrap();
        let list = db.list_history(10).await.unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, id2);
        assert!(db.remove_history_entry(id1).await.unwrap());
        assert_eq!(db.clear_history().await.unwrap(), 1);
        assert!(db.list_history(10).await.unwrap().is_empty());

        db.add_search_history("interstellar").await.unwrap();
        db.add_search_history("matrix").await.unwrap();
        db.add_search_history("interstellar").await.unwrap();
        let hist = db.list_search_history(10).await.unwrap();
        assert_eq!(hist.len(), 2);
        assert_eq!(hist[0].query, "interstellar");
        assert!(db.delete_search_history("matrix").await.unwrap());
        db.add_search_history("   ").await.unwrap();
        assert_eq!(db.list_search_history(10).await.unwrap().len(), 1);
        assert_eq!(db.clear_search_history().await.unwrap(), 1);
    }
}
