//! Metadata cache boundary + in-memory TTL cache used by tests/dev.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use laflix_core::Result;
use serde_json::Value;
use tokio::sync::RwLock;

/// Backing cache for normalized metadata values. The SQLite-backed
/// implementation lives in `laflix-database`; failures are logged and ignored
/// by the engine so a broken cache never breaks a request.
#[async_trait]
pub trait MetadataCache: Send + Sync {
    async fn get(&self, key: &str) -> Result<Option<Value>>;
    async fn put(&self, key: &str, value: &Value, ttl_secs: i64) -> Result<()>;
}

/// Default cache when no persistent cache is wired: stores nothing.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopCache;

#[async_trait]
impl MetadataCache for NoopCache {
    async fn get(&self, _key: &str) -> Result<Option<Value>> {
        Ok(None)
    }

    async fn put(&self, _key: &str, _value: &Value, _ttl_secs: i64) -> Result<()> {
        Ok(())
    }
}

struct Entry {
    value: Value,
    expires_at: Instant,
}

/// Longest TTL we will turn into an `Instant` (10 years) so absurd durations
/// cannot overflow the clock addition.
const MAX_TTL_SECS: u64 = 10 * 365 * 24 * 60 * 60;

/// TTL-aware in-memory [`MetadataCache`] for tests and development.
#[derive(Default)]
pub struct MemoryCache {
    entries: RwLock<HashMap<String, Entry>>,
}

impl MemoryCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of entries currently held (including not-yet-pruned expired ones).
    pub async fn len(&self) -> usize {
        self.entries.read().await.len()
    }

    pub async fn is_empty(&self) -> bool {
        self.entries.read().await.is_empty()
    }

    pub async fn clear(&self) {
        self.entries.write().await.clear();
    }
}

#[async_trait]
impl MetadataCache for MemoryCache {
    async fn get(&self, key: &str) -> Result<Option<Value>> {
        let now = Instant::now();
        let expired = {
            let guard = self.entries.read().await;
            match guard.get(key) {
                Some(entry) if entry.expires_at > now => return Ok(Some(entry.value.clone())),
                Some(_) => true,
                None => return Ok(None),
            }
        };
        if expired {
            self.entries.write().await.remove(key);
        }
        Ok(None)
    }

    async fn put(&self, key: &str, value: &Value, ttl_secs: i64) -> Result<()> {
        if ttl_secs <= 0 {
            self.entries.write().await.remove(key);
            return Ok(());
        }
        let ttl = (ttl_secs as u64).min(MAX_TTL_SECS);
        let entry = Entry {
            value: value.clone(),
            expires_at: Instant::now() + Duration::from_secs(ttl),
        };
        self.entries.write().await.insert(key.to_string(), entry);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn noop_cache_never_stores() {
        let cache = NoopCache;
        cache.put("k", &json!({"a": 1}), 60).await.unwrap();
        assert_eq!(cache.get("k").await.unwrap(), None);
    }

    #[tokio::test]
    async fn memory_cache_roundtrip_and_ttl() {
        let cache = MemoryCache::new();
        cache.put("k", &json!({"a": 1}), 60).await.unwrap();
        assert_eq!(cache.get("k").await.unwrap(), Some(json!({"a": 1})));
        assert_eq!(cache.len().await, 1);

        // Zero / negative TTL never becomes visible.
        cache.put("zero", &json!(1), 0).await.unwrap();
        cache.put("neg", &json!(1), -5).await.unwrap();
        assert_eq!(cache.get("zero").await.unwrap(), None);
        assert_eq!(cache.get("neg").await.unwrap(), None);

        // Overwrite with a short TTL, wait it out, confirm expiry.
        cache.put("k", &json!({"a": 2}), 1).await.unwrap();
        assert_eq!(cache.get("k").await.unwrap(), Some(json!({"a": 2})));
        tokio::time::sleep(Duration::from_millis(1150)).await;
        assert_eq!(cache.get("k").await.unwrap(), None);
        assert_eq!(cache.len().await, 0);
    }
}
