use laflix_core::{AddonPermissions, AddonStatus, InstalledAddon, LaflixError, Result, AddonManifest};
use serde_json::Map;
use sqlx::Row;

use crate::{map_sqlx, parse_ts, parse_ts_opt, Database};

fn status_str(status: AddonStatus) -> &'static str {
    match status {
        AddonStatus::Connected => "connected",
        AddonStatus::Degraded => "degraded",
        AddonStatus::Unreachable => "unreachable",
        AddonStatus::Disabled => "disabled",
    }
}

fn status_from_str(raw: &str) -> AddonStatus {
    match raw {
        "connected" => AddonStatus::Connected,
        "degraded" => AddonStatus::Degraded,
        "unreachable" => AddonStatus::Unreachable,
        _ => AddonStatus::Disabled,
    }
}

impl Database {
    pub async fn list_addons(&self) -> Result<Vec<InstalledAddon>> {
        let rows = sqlx::query("SELECT * FROM addons ORDER BY name COLLATE NOCASE ASC")
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx)?;
        rows.iter().map(row_to_addon).collect()
    }

    pub async fn get_addon(&self, id: &str) -> Result<Option<InstalledAddon>> {
        let row = sqlx::query("SELECT * FROM addons WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx)?;
        row.as_ref().map(row_to_addon).transpose()
    }

    pub async fn upsert_addon(&self, addon: &InstalledAddon) -> Result<()> {
        let manifest_json = serde_json::to_string(&addon.manifest)
            .map_err(|e| LaflixError::Database(format!("serialize manifest: {e}")))?;
        let permissions_json = serde_json::to_string(&addon.permissions)
            .map_err(|e| LaflixError::Database(format!("serialize permissions: {e}")))?;
        let config_json = serde_json::to_string(&addon.config)
            .map_err(|e| LaflixError::Database(format!("serialize config: {e}")))?;
        sqlx::query(
            "INSERT INTO addons (id, name, version, description, logo, background, url, manifest_url,
                                 manifest_json, enabled, status, last_error, last_checked_at, installed_at,
                                 permissions_json, config_json, configured_url)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name, version = excluded.version, description = excluded.description,
                logo = excluded.logo, background = excluded.background, url = excluded.url,
                manifest_url = excluded.manifest_url, manifest_json = excluded.manifest_json,
                enabled = excluded.enabled, status = excluded.status, last_error = excluded.last_error,
                last_checked_at = excluded.last_checked_at, installed_at = excluded.installed_at,
                permissions_json = excluded.permissions_json, config_json = excluded.config_json,
                configured_url = excluded.configured_url",
        )
        .bind(&addon.id)
        .bind(&addon.name)
        .bind(&addon.version)
        .bind(&addon.description)
        .bind(&addon.logo)
        .bind(&addon.background)
        .bind(&addon.url)
        .bind(&addon.manifest_url)
        .bind(manifest_json)
        .bind(addon.enabled as i64)
        .bind(status_str(addon.status))
        .bind(&addon.last_error)
        .bind(addon.last_checked_at.map(|t| t.to_rfc3339()))
        .bind(addon.installed_at.to_rfc3339())
        .bind(permissions_json)
        .bind(config_json)
        .bind(&addon.configured_url)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn delete_addon(&self, id: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM addons WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(res.rows_affected() > 0)
    }
}

fn row_to_addon(row: &sqlx::sqlite::SqliteRow) -> Result<InstalledAddon> {
    let get_str = |col: &str| -> Result<String> { row.try_get::<String, _>(col).map_err(map_sqlx) };
    let opt = |col: &str| -> Result<Option<String>> { row.try_get::<Option<String>, _>(col).map_err(map_sqlx) };

    let manifest_raw = get_str("manifest_json")?;
    let manifest: AddonManifest = serde_json::from_str(&manifest_raw)
        .map_err(|e| LaflixError::Database(format!("corrupt addon manifest: {e}")))?;
    let permissions: AddonPermissions = serde_json::from_str(&get_str("permissions_json")?)
        .unwrap_or_default();
    let config_value = serde_json::from_str::<serde_json::Value>(&get_str("config_json")?)
        .unwrap_or_else(|_| serde_json::json!({}));
    let config: Map<String, serde_json::Value> = config_value.as_object().cloned().unwrap_or_default();
    let installed_at = parse_ts(&get_str("installed_at")?);
    let last_checked_at = parse_ts_opt(opt("last_checked_at")?);

    Ok(InstalledAddon {
        id: get_str("id")?,
        name: get_str("name")?,
        version: get_str("version")?,
        description: opt("description")?,
        logo: opt("logo")?,
        background: opt("background")?,
        url: get_str("url")?,
        manifest_url: get_str("manifest_url")?,
        manifest,
        enabled: get_str_row_bool(row, "enabled")?,
        status: status_from_str(&get_str("status")?),
        last_error: opt("last_error")?,
        last_checked_at,
        installed_at,
        permissions,
        config,
        configured_url: opt("configured_url")?,
    })
}

fn get_str_row_bool(row: &sqlx::sqlite::SqliteRow, col: &str) -> Result<bool> {
    let v: i64 = row.try_get(col).map_err(map_sqlx)?;
    Ok(v != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use laflix_core::{AddonManifest, ManifestCatalog, ManifestResource};

    pub(crate) fn sample_addon(id: &str) -> InstalledAddon {
        let manifest = AddonManifest {
            id: id.into(),
            version: "1.2.3".into(),
            name: "Sample".into(),
            description: Some("desc".into()),
            logo: None,
            background: None,
            resources: vec![ManifestResource::Name("catalog".into())],
            types: vec!["movie".into()],
            catalogs: vec![ManifestCatalog {
                media_type: "movie".into(),
                id: "top".into(),
                name: Some("Popular".into()),
                genres: None,
                extra: vec![],
                extra_supported: vec!["search".into()],
                extra_required: vec![],
            }],
            id_prefixes: vec!["tt".into()],
            addon_catalogs: vec![],
            behavior_hints: Default::default(),
            config: None,
            contact_email: None,
        };
        InstalledAddon {
            id: id.into(),
            name: "Sample".into(),
            version: "1.2.3".into(),
            description: Some("desc".into()),
            logo: None,
            background: None,
            url: "https://example.test".into(),
            manifest_url: "https://example.test/manifest.json".into(),
            manifest,
            enabled: true,
            status: AddonStatus::Connected,
            last_error: None,
            last_checked_at: Some(Utc::now()),
            installed_at: Utc::now(),
            permissions: AddonPermissions::default(),
            config: Map::new(),
            configured_url: None,
        }
    }

    #[tokio::test]
    async fn addon_upsert_list_delete() {
        let db = Database::connect_memory().await.unwrap();
        let mut a = sample_addon("org.test.one");
        db.upsert_addon(&a).await.unwrap();
        let loaded = db.get_addon("org.test.one").await.unwrap().unwrap();
        assert_eq!(loaded.name, "Sample");
        assert!(loaded.enabled);
        assert_eq!(loaded.status, AddonStatus::Connected);
        assert_eq!(loaded.manifest.catalogs.len(), 1);

        a.enabled = false;
        a.status = AddonStatus::Disabled;
        a.config.insert("token".into(), serde_json::json!("abc"));
        db.upsert_addon(&a).await.unwrap();
        let loaded = db.get_addon("org.test.one").await.unwrap().unwrap();
        assert!(!loaded.enabled);
        assert_eq!(loaded.config.get("token").unwrap(), "abc");

        assert!(db.delete_addon("org.test.one").await.unwrap());
        assert!(db.get_addon("org.test.one").await.unwrap().is_none());
    }
}
