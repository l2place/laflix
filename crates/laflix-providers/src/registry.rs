//! Provider assembly: one add-on provider plus validated user records.

use std::sync::Arc;

use laflix_addons::AddonManager;
use laflix_core::{ProviderKind, ProviderRecord, Result};

use crate::addon_streams::AddonStreamsProvider;
use crate::direct_url::DirectUrlProvider;
use crate::local_library::LocalLibraryProvider;
use crate::request::StreamProvider;

/// Builds the validated provider list for a request.
pub struct ProviderRegistry;

impl ProviderRegistry {
    /// All providers for a request: the single [`AddonStreamsProvider`] (always
    /// present, first; returns empty when no add-on streams apply) followed by
    /// one provider per enabled [`ProviderRecord`], sorted by `priority`
    /// descending then `id` ascending. Invalid records are logged and skipped,
    /// never failing the whole request.
    pub fn build(
        addons: Arc<AddonManager>,
        records: &[ProviderRecord],
    ) -> Vec<Arc<dyn StreamProvider>> {
        let mut providers: Vec<Arc<dyn StreamProvider>> = Vec::with_capacity(records.len() + 1);
        providers.push(Arc::new(AddonStreamsProvider::new(addons)));

        let mut enabled: Vec<&ProviderRecord> = records.iter().filter(|record| record.enabled).collect();
        enabled.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then_with(|| a.id.cmp(&b.id))
        });

        for record in enabled {
            match build_provider(record) {
                Ok(provider) => providers.push(provider),
                Err(err) => {
                    tracing::warn!(
                        provider_id = %record.id,
                        provider_kind = ?record.kind,
                        error = %err,
                        "skipping invalid provider record"
                    );
                }
            }
        }
        providers
    }
}

/// Validate a [`ProviderRecord`]'s config for its kind and build the provider.
pub fn build_provider(record: &ProviderRecord) -> Result<Arc<dyn StreamProvider>> {
    match record.kind {
        ProviderKind::DirectUrl => Ok(Arc::new(DirectUrlProvider::new(record)?)),
        ProviderKind::LocalLibrary => Ok(Arc::new(LocalLibraryProvider::new(record)?)),
    }
}

/// Validate a record's config for its kind without keeping the provider.
/// Returns `InvalidInput` with a human-readable reason when invalid.
pub fn validate_provider_record(record: &ProviderRecord) -> Result<()> {
    match record.kind {
        ProviderKind::DirectUrl => DirectUrlProvider::new(record).map(|_| ()),
        ProviderKind::LocalLibrary => LocalLibraryProvider::new(record).map(|_| ()),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use chrono::Utc;
    use laflix_addons::{MemoryAddonStore, StremioClient};
    use laflix_core::LaflixError;
    use serde_json::json;

    use super::*;

    async fn test_addon_manager() -> Arc<AddonManager> {
        let client = StremioClient::new(Duration::from_secs(5), false).expect("client");
        let manager = AddonManager::load(MemoryAddonStore::shared(), client)
            .await
            .expect("manager");
        Arc::new(manager)
    }

    fn record(
        id: &str,
        kind: ProviderKind,
        config: serde_json::Value,
        enabled: bool,
        priority: i32,
    ) -> ProviderRecord {
        ProviderRecord {
            id: id.to_string(),
            kind,
            name: format!("Provider {id}"),
            config,
            enabled,
            priority,
            created_at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn build_provider_constructs_valid_records_and_rejects_invalid_ones() {
        let direct = record(
            "direct",
            ProviderKind::DirectUrl,
            json!({ "urlTemplate": "https://cdn.example/{id}.m3u8" }),
            true,
            0,
        );
        let provider = build_provider(&direct).unwrap();
        assert_eq!(provider.id(), "direct");
        assert_eq!(provider.name(), "Provider direct");
        assert_eq!(provider.kind(), "direct_url");

        let local = record(
            "local",
            ProviderKind::LocalLibrary,
            json!({ "roots": ["C:/media"] }),
            true,
            0,
        );
        let provider = build_provider(&local).unwrap();
        assert_eq!(provider.id(), "local");
        assert_eq!(provider.kind(), "local_library");

        let bad_direct = record(
            "bad-direct",
            ProviderKind::DirectUrl,
            json!({ "entries": [{ "matchId": "tt1", "url": "ftp://host/x" }] }),
            true,
            0,
        );
        assert!(matches!(
            build_provider(&bad_direct),
            Err(LaflixError::InvalidInput(_))
        ));

        let bad_local = record(
            "bad-local",
            ProviderKind::LocalLibrary,
            json!({ "roots": [] }),
            true,
            0,
        );
        assert!(matches!(
            build_provider(&bad_local),
            Err(LaflixError::InvalidInput(_))
        ));

        assert!(validate_provider_record(&direct).is_ok());
        assert!(validate_provider_record(&bad_local).is_err());
    }

    #[tokio::test]
    async fn registry_orders_addons_first_then_enabled_by_priority_then_id_and_skips_invalid() {
        let addons = test_addon_manager().await;
        let records = vec![
            record(
                "b-direct",
                ProviderKind::DirectUrl,
                json!({ "urlTemplate": "https://cdn.example/b/{id}.mp4" }),
                true,
                10,
            ),
            record(
                "a-direct",
                ProviderKind::DirectUrl,
                json!({ "urlTemplate": "https://cdn.example/a/{id}.mp4" }),
                true,
                10,
            ),
            record(
                "top-local",
                ProviderKind::LocalLibrary,
                json!({ "roots": ["C:/media"] }),
                true,
                50,
            ),
            record(
                "disabled-king",
                ProviderKind::LocalLibrary,
                json!({ "roots": ["C:/media"] }),
                false,
                1000,
            ),
            record(
                "invalid-direct",
                ProviderKind::DirectUrl,
                json!({ "mode": "rtmp" }),
                true,
                20,
            ),
            record(
                "invalid-local",
                ProviderKind::LocalLibrary,
                json!({ "roots": [] }),
                true,
                30,
            ),
            record(
                "negative-priority",
                ProviderKind::DirectUrl,
                json!({}),
                true,
                -5,
            ),
        ];

        let providers = ProviderRegistry::build(addons, &records);
        let ids: Vec<&str> = providers.iter().map(|p| p.id()).collect();
        assert_eq!(
            ids,
            vec!["addons", "top-local", "a-direct", "b-direct", "negative-priority"]
        );
        // The add-on provider is always first and reports the contract identity.
        assert_eq!(providers[0].kind(), "addon");
        assert_eq!(providers[0].name(), "Add-on streams");
        assert_eq!(providers[1].kind(), "local_library");
        assert_eq!(providers[2].kind(), "direct_url");
    }

    #[tokio::test]
    async fn registry_with_no_records_contains_only_the_addon_provider() {
        let addons = test_addon_manager().await;
        let providers = ProviderRegistry::build(addons, &[]);
        assert_eq!(providers.len(), 1);
        assert_eq!(providers[0].id(), "addons");
        assert_eq!(providers[0].kind(), "addon");
    }
}
