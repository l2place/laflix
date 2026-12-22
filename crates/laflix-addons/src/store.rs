//! Persistence boundary for installed add-ons + the in-memory test store.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use laflix_core::{InstalledAddon, LaflixError, Result};
use tokio::sync::RwLock;

/// Storage backend for installed add-ons. The SQLite-backed implementation
/// lives in `laflix-database`; tests use [`MemoryAddonStore`].
#[async_trait]
pub trait AddonStore: Send + Sync {
    async fn list_addons(&self) -> Result<Vec<InstalledAddon>>;
    async fn save_addon(&self, addon: &InstalledAddon) -> Result<()>;
    async fn delete_addon(&self, id: &str) -> Result<()>;
}

/// In-memory [`AddonStore`] keyed by add-on id. Cheap to clone behind `Arc`.
#[derive(Default)]
pub struct MemoryAddonStore {
    addons: RwLock<HashMap<String, InstalledAddon>>,
}

impl MemoryAddonStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Convenience constructor so callers do not have to spell out the `Arc`
    /// coercion twice.
    pub fn shared() -> Arc<dyn AddonStore> {
        Arc::new(Self::new())
    }

    pub async fn len(&self) -> usize {
        self.addons.read().await.len()
    }

    pub async fn is_empty(&self) -> bool {
        self.addons.read().await.is_empty()
    }
}

#[async_trait]
impl AddonStore for MemoryAddonStore {
    async fn list_addons(&self) -> Result<Vec<InstalledAddon>> {
        Ok(self.addons.read().await.values().cloned().collect())
    }

    async fn save_addon(&self, addon: &InstalledAddon) -> Result<()> {
        if addon.id.trim().is_empty() {
            return Err(LaflixError::Database(
                "cannot persist add-on with empty id".into(),
            ));
        }
        self.addons
            .write()
            .await
            .insert(addon.id.clone(), addon.clone());
        Ok(())
    }

    async fn delete_addon(&self, id: &str) -> Result<()> {
        self.addons.write().await.remove(id);
        Ok(())
    }
}
