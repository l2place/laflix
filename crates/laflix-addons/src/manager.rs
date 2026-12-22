//! Installed add-on lifecycle: persistence-backed registry of installed
//! manifests, enable/permission/config updates and live health checks.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Instant;

use chrono::{DateTime, Utc};
use laflix_core::{
    AddonConfigUpdate, AddonHealth, AddonPermissions, AddonStatus, InstalledAddon, LaflixError,
    Result, RegistryAddon,
};
use tokio::sync::Mutex;

use crate::client::{StremioClient, CURATED_REGISTRY_URLS};
use crate::normalize;
use crate::store::AddonStore;

/// Result of asking an add-on for its current manifest.
enum Probe {
    Healthy {
        manifest_version: String,
        latency_ms: u64,
    },
    Failed(String),
}

/// Owns the installed add-on set. Mutations are serialized through an async
/// mutex; the in-memory cache uses a std `RwLock` that is never held across an
/// await point.
pub struct AddonManager {
    store: Arc<dyn AddonStore>,
    client: StremioClient,
    addons: RwLock<HashMap<String, InstalledAddon>>,
    mutations: Mutex<()>,
}

impl AddonManager {
    /// Load persisted add-ons from the store into the in-memory cache.
    pub async fn load(store: Arc<dyn AddonStore>, client: StremioClient) -> Result<Self> {
        let persisted = store.list_addons().await.map_err(map_store_error)?;
        let mut map = HashMap::with_capacity(persisted.len());
        for addon in persisted {
            map.insert(addon.id.clone(), addon);
        }
        Ok(Self {
            store,
            client,
            addons: RwLock::new(map),
            mutations: Mutex::new(()),
        })
    }

    pub fn client(&self) -> &StremioClient {
        &self.client
    }

    pub fn store(&self) -> Arc<dyn AddonStore> {
        Arc::clone(&self.store)
    }

    fn read_addons(&self) -> std::sync::RwLockReadGuard<'_, HashMap<String, InstalledAddon>> {
        self.addons.read().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write_addons(&self) -> std::sync::RwLockWriteGuard<'_, HashMap<String, InstalledAddon>> {
        self.addons.write().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Snapshot sorted by name (case-insensitive), then id.
    pub fn list(&self) -> Vec<InstalledAddon> {
        let mut out: Vec<InstalledAddon> = self.read_addons().values().cloned().collect();
        out.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        });
        out
    }

    pub fn get(&self, id: &str) -> Option<InstalledAddon> {
        self.read_addons().get(id).cloned()
    }

    /// Re-read the persisted add-on set into the in-memory cache (used after
    /// backup import writes add-ons directly to the database).
    pub async fn reload(&self) -> Result<()> {
        let _guard = self.mutations.lock().await;
        let persisted = self.store.list_addons().await.map_err(map_store_error)?;
        let mut map = HashMap::with_capacity(persisted.len());
        for addon in persisted {
            map.insert(addon.id.clone(), addon);
        }
        *self.write_addons() = map;
        Ok(())
    }

    /// Accepts `https://host/manifest.json`, `https://host` or `https://host/`.
    /// Fetches + validates manifest, upserts by manifest id, persists.
    pub async fn install(&self, manifest_url: &str) -> Result<InstalledAddon> {
        let _guard = self.mutations.lock().await;
        let normalized = normalize::normalize_manifest_url(manifest_url)?;
        let manifest = self.client.fetch_manifest(&normalized).await?;
        let base_url = normalize::derive_base_url(&normalized)?;
        let now = Utc::now();

        let existing = self.get(&manifest.id);
        let record = match existing {
            Some(prev) => {
                if prev.manifest_url == normalized {
                    return Err(LaflixError::Conflict(format!(
                        "add-on '{}' is already installed",
                        manifest.id
                    )));
                }
                // Same manifest id from a new URL: refresh the manifest/url
                // while keeping the user's enable state, permissions and config.
                let mut rec = prev.clone();
                rec.name = manifest.name.clone();
                rec.version = manifest.version.clone();
                rec.description = manifest.description.clone();
                rec.logo = manifest.logo.clone();
                rec.background = manifest.background.clone();
                rec.url = base_url;
                rec.manifest_url = normalized;
                rec.manifest = manifest;
                rec.last_checked_at = Some(now);
                rec.last_error = None;
                rec.status = if rec.enabled && rec.permissions.network {
                    AddonStatus::Connected
                } else {
                    AddonStatus::Disabled
                };
                rec
            }
            None => InstalledAddon {
                id: manifest.id.clone(),
                name: manifest.name.clone(),
                version: manifest.version.clone(),
                description: manifest.description.clone(),
                logo: manifest.logo.clone(),
                background: manifest.background.clone(),
                url: base_url,
                manifest_url: normalized,
                manifest,
                enabled: true,
                status: AddonStatus::Connected,
                last_error: None,
                last_checked_at: Some(now),
                installed_at: now,
                permissions: AddonPermissions::default(),
                config: serde_json::Map::new(),
                configured_url: None,
            },
        };

        self.store.save_addon(&record).await.map_err(map_store_error)?;
        self.write_addons().insert(record.id.clone(), record.clone());
        Ok(record)
    }

    /// Remove an installed add-on. Returns `false` when it was not installed.
    pub async fn remove(&self, id: &str) -> Result<bool> {
        let _guard = self.mutations.lock().await;
        if !self.read_addons().contains_key(id) {
            return Ok(false);
        }
        self.store.delete_addon(id).await.map_err(map_store_error)?;
        self.write_addons().remove(id);
        Ok(true)
    }

    /// Enable or disable an add-on. Disabling forces status `Disabled`;
    /// enabling re-checks health best-effort.
    pub async fn set_enabled(&self, id: &str, enabled: bool) -> Result<InstalledAddon> {
        self.update(
            id,
            AddonConfigUpdate {
                enabled: Some(enabled),
                permissions: None,
                config: None,
            },
        )
        .await
    }

    /// Applies enable flag, permissions and/or config map. A network permission
    /// of `false` forces status `Disabled`; `true` re-checks health best-effort.
    pub async fn update(&self, id: &str, patch: AddonConfigUpdate) -> Result<InstalledAddon> {
        let _guard = self.mutations.lock().await;
        let mut rec = self.get(id).ok_or_else(|| not_found(id))?;
        if let Some(enabled) = patch.enabled {
            rec.enabled = enabled;
        }
        if let Some(permissions) = patch.permissions {
            rec.permissions = permissions;
        }
        if let Some(config) = patch.config {
            rec.config = config;
        }

        let now = Utc::now();
        if !rec.enabled || !rec.permissions.network {
            rec.status = AddonStatus::Disabled;
            rec.last_error = None;
        } else {
            rec.status = AddonStatus::Connected;
            rec.last_error = None;
            let probe = self.probe(&rec).await;
            let _ = apply_probe(&mut rec, probe, now);
        }

        self.store.save_addon(&rec).await.map_err(map_store_error)?;
        self.write_addons().insert(rec.id.clone(), rec.clone());
        Ok(rec)
    }

    /// Probe the add-on's manifest URL. A changed manifest id is a failure:
    /// the endpoint no longer serves the installed add-on.
    async fn probe(&self, addon: &InstalledAddon) -> Probe {
        let started = Instant::now();
        match self.client.fetch_manifest(&addon.manifest_url).await {
            Ok(manifest) => {
                if manifest.id != addon.id {
                    return Probe::Failed(format!(
                        "manifest id mismatch: expected '{}', got '{}'",
                        addon.id, manifest.id
                    ));
                }
                let latency_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
                Probe::Healthy {
                    manifest_version: manifest.version,
                    latency_ms,
                }
            }
            Err(err) => Probe::Failed(err.to_string()),
        }
    }

    /// Fetch the manifest for an installed add-on and update its reachability.
    pub async fn check_health(&self, id: &str) -> Result<AddonHealth> {
        let _guard = self.mutations.lock().await;
        let mut rec = self.get(id).ok_or_else(|| not_found(id))?;
        let now = Utc::now();
        let health = if !rec.enabled || !rec.permissions.network {
            rec.status = AddonStatus::Disabled;
            rec.last_error = None;
            AddonHealth {
                addon_id: rec.id.clone(),
                healthy: false,
                status: AddonStatus::Disabled,
                manifest_version: None,
                installed_version: rec.version.clone(),
                update_available: false,
                latency_ms: None,
                error: None,
                checked_at: now,
            }
        } else {
            let probe = self.probe(&rec).await;
            apply_probe(&mut rec, probe, now)
        };
        self.store.save_addon(&rec).await.map_err(map_store_error)?;
        self.write_addons().insert(rec.id.clone(), rec);
        Ok(health)
    }

    /// Health-check every installed add-on, in name order.
    pub async fn check_all_health(&self) -> Result<Vec<AddonHealth>> {
        let ids: Vec<String> = self.list().into_iter().map(|a| a.id).collect();
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push(self.check_health(&id).await?);
        }
        Ok(out)
    }

    /// Curated verified registry URLs (real, live-checked manifests):
    /// Cinemeta `https://v3-cinemeta.strem.io/manifest.json`,
    /// OpenSubtitles v3 `https://opensubtitles-v3.strem.io/manifest.json`,
    /// WatchHub `https://watchhub.strem.io/manifest.json`.
    pub fn curated_registry() -> Vec<&'static str> {
        CURATED_REGISTRY_URLS.to_vec()
    }

    /// Convenience wrapper around [`StremioClient::registry`] for the add-ons
    /// currently installed in this manager.
    pub async fn registry(&self) -> Result<Vec<RegistryAddon>> {
        self.client.registry(&self.list()).await
    }
}

fn not_found(id: &str) -> LaflixError {
    LaflixError::NotFound(format!("add-on '{id}' is not installed"))
}

/// Flip a probed record's health fields and produce the matching `AddonHealth`.
fn apply_probe(rec: &mut InstalledAddon, probe: Probe, now: DateTime<Utc>) -> AddonHealth {
    match probe {
        Probe::Healthy {
            manifest_version,
            latency_ms,
        } => {
            rec.status = AddonStatus::Connected;
            rec.last_error = None;
            rec.last_checked_at = Some(now);
            let update_available = manifest_version != rec.version;
            AddonHealth {
                addon_id: rec.id.clone(),
                healthy: true,
                status: AddonStatus::Connected,
                manifest_version: Some(manifest_version),
                installed_version: rec.version.clone(),
                update_available,
                latency_ms: Some(latency_ms),
                error: None,
                checked_at: now,
            }
        }
        Probe::Failed(message) => {
            rec.status = AddonStatus::Unreachable;
            rec.last_error = Some(message.clone());
            rec.last_checked_at = Some(now);
            AddonHealth {
                addon_id: rec.id.clone(),
                healthy: false,
                status: AddonStatus::Unreachable,
                manifest_version: None,
                installed_version: rec.version.clone(),
                update_available: false,
                latency_ms: None,
                error: Some(message),
                checked_at: now,
            }
        }
    }
}

/// Keep `Database`/`Io` store errors as-is; wrap anything else so a store
/// failure never surfaces as an unrelated error class.
fn map_store_error(err: LaflixError) -> LaflixError {
    match err {
        LaflixError::Database(_) | LaflixError::Io(_) => err,
        other => LaflixError::Database(other.to_string()),
    }
}
