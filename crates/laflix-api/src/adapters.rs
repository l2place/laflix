//! Adapters connecting the SQLite database to the storage traits declared by
//! `laflix-addons` (add-on persistence) and `laflix-metadata` (metadata cache).

use std::sync::Arc;

use async_trait::async_trait;
use laflix_addons::{AddonManager, AddonStore, StremioClient};
use laflix_core::{InstalledAddon, LaflixError, Result};
use laflix_database::Database;
use laflix_metadata::MetadataCache;
use serde_json::Value;

pub struct SqliteAddonStore {
    db: Arc<Database>,
}

impl SqliteAddonStore {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }
}

#[async_trait]
impl AddonStore for SqliteAddonStore {
    async fn list_addons(&self) -> Result<Vec<InstalledAddon>> {
        self.db.list_addons().await
    }

    async fn save_addon(&self, addon: &InstalledAddon) -> Result<()> {
        self.db.upsert_addon(addon).await
    }

    async fn delete_addon(&self, id: &str) -> Result<()> {
        self.db.delete_addon(id).await.map(|_| ())
    }
}

pub struct DbMetadataCache {
    db: Arc<Database>,
}

impl DbMetadataCache {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }
}

#[async_trait]
impl MetadataCache for DbMetadataCache {
    async fn get(&self, key: &str) -> Result<Option<Value>> {
        self.db.cache_get(key).await
    }

    async fn put(&self, key: &str, value: &Value, ttl_secs: i64) -> Result<()> {
        self.db.cache_put(key, value, ttl_secs).await
    }
}

/// Build the add-on manager from persisted state. The client timeout comes from
/// the streaming settings; hooks are restricted to public hosts unless the user
/// explicitly allowed local-network add-ons.
pub async fn build_addon_manager(
    db: Arc<Database>,
    addon_timeout_secs: u64,
    allow_local_network: bool,
) -> Result<Arc<AddonManager>> {
    let client = StremioClient::new(
        std::time::Duration::from_secs(addon_timeout_secs.clamp(2, 120)),
        allow_local_network,
    )?;
    let store = Arc::new(SqliteAddonStore::new(db));
    let manager = AddonManager::load(store, client).await?;
    Ok(Arc::new(manager))
}

/// Rebuild the add-on manager after settings that affect the HTTP client
/// (timeout, local-network permission) changed. Returns an error only if the
/// client cannot be constructed; persisted add-ons are never touched.
pub async fn rebuild_addon_manager(
    db: Arc<Database>,
    addon_timeout_secs: u64,
    allow_local_network: bool,
) -> Result<Arc<AddonManager>> {
    build_addon_manager(db, addon_timeout_secs, allow_local_network).await
}

/// Convenience for route handlers that need to map a poisoned/sync error.
pub fn internal(message: impl Into<String>) -> LaflixError {
    LaflixError::Other(message.into())
}
