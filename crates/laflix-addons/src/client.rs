//! Stremio add-on protocol client: manifest, catalog, meta, stream, subtitle
//! and addon-catalog endpoints over an SSRF-guarded HTTP client.

use std::collections::HashSet;
use std::time::Duration;

use futures::stream::{self, StreamExt};
use laflix_core::{
    AddonManifest, CatalogPage, InstalledAddon, LaflixError, MetaDetail, RegistryAddon, Result,
    SubtitleRef,
};
use serde_json::Value;

use crate::net;
use crate::normalize;
use crate::stream::{parse_subtitle_refs, StremioStream, MAX_STREAMS};

/// Hard response body caps from the internal contract.
pub const MAX_MANIFEST_BYTES: usize = 512 * 1024;
pub const MAX_CATALOG_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_META_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_STREAMS_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_ADDON_CATALOG_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_SUBTITLES_BYTES: usize = 4 * 1024 * 1024;

/// Maximum entries accepted from one `addon_catalog` response.
pub const MAX_ADDON_CATALOG_ENTRIES: usize = 500;
/// Upper bound on the live registry result (`registry()`).
pub const MAX_REGISTRY_ENTRIES: usize = 60;
const REGISTRY_CONCURRENCY: usize = 8;
const REGISTRY_MAX_CATALOG_CALLS: usize = 24;
const REGISTRY_MAX_CATALOGS_PER_ADDON: usize = 10;

/// Curated verified public manifest URLs shipped with LAFLIX. Every one is
/// re-checked live by [`StremioClient::registry`] before being shown.
pub const CURATED_REGISTRY_URLS: [&str; 3] = [
    "https://v3-cinemeta.strem.io/manifest.json",
    "https://opensubtitles-v3.strem.io/manifest.json",
    "https://watchhub.strem.io/manifest.json",
];

/// Stremio-compatible add-on HTTP client.
///
/// One `reqwest::Client` is built once through `laflix_security`; every
/// request is URL-policy validated before dispatch and every body is read
/// through a hard byte cap.
#[derive(Clone)]
pub struct StremioClient {
    http: reqwest::Client,
    timeout: Duration,
    allow_local_network: bool,
}

impl StremioClient {
    /// `timeout` applies per request. `allow_local_network = false` blocks
    /// loopback/private/link-local targets via `laflix_security`.
    pub fn new(timeout: Duration, allow_local_network: bool) -> Result<Self> {
        let timeout = if timeout.is_zero() {
            Duration::from_secs(20)
        } else {
            timeout
        };
        let http = net::build_client(timeout, allow_local_network)?;
        Ok(Self {
            http,
            timeout,
            allow_local_network,
        })
    }

    /// Per-request timeout configured at construction.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Whether loopback/private targets are permitted for this client.
    pub fn allows_local_network(&self) -> bool {
        self.allow_local_network
    }

    // -- internals ---------------------------------------------------------

    fn require_enabled(addon: &InstalledAddon, resource: &str) -> Result<()> {
        if !addon.enabled {
            return Err(LaflixError::PermissionDenied(format!(
                "add-on '{}' is disabled",
                addon.id
            )));
        }
        if !addon.permissions.network {
            return Err(LaflixError::PermissionDenied(format!(
                "add-on '{}' does not have network permission",
                addon.id
            )));
        }
        if !addon.permissions.permits_resource(resource) {
            return Err(LaflixError::PermissionDenied(format!(
                "add-on '{}' is not permitted to use resource '{resource}'",
                addon.id
            )));
        }
        Ok(())
    }

    fn require_resource(
        addon: &InstalledAddon,
        resource: &str,
        media_type: &str,
        id: &str,
    ) -> Result<()> {
        if addon
            .manifest
            .supports_resource(resource, media_type, id)
        {
            return Ok(());
        }
        Err(LaflixError::Unsupported(format!(
            "add-on '{}' does not expose resource '{resource}' for {media_type}/{id}",
            addon.id
        )))
    }

    async fn get_json(&self, url: &str, cap: usize, what: &str) -> Result<Value> {
        let bytes = net::fetch_limited(
            &self.http,
            url,
            cap,
            self.allow_local_network,
        )
        .await
        .map_err(|e| prefix_error(e, what))?;
        serde_json::from_slice::<Value>(&bytes)
            .map_err(|e| LaflixError::Upstream(format!("malformed JSON in {what} response: {e}")))
    }

    // -- public API --------------------------------------------------------

    /// GET + parse + validate a manifest. Size cap 512 KiB.
    pub async fn fetch_manifest(&self, url: &str) -> Result<AddonManifest> {
        let normalized = normalize::normalize_manifest_url(url)?;
        let value = self.get_json(&normalized, MAX_MANIFEST_BYTES, "manifest").await?;
        normalize::parse_manifest(&value)
    }

    /// Fetch one catalog page. `extra` pairs are appended in order as
    /// `key=value&key2=value2` after URL-encoding, e.g. `search=the%20matrix`.
    /// Enforces `addon.enabled`, `addon.permissions.permits_resource("catalog")`,
    /// manifest `catalog` resource support for `(media_type, catalog_id)`.
    pub async fn fetch_catalog(
        &self,
        addon: &InstalledAddon,
        catalog_id: &str,
        media_type: &str,
        extra: &[(String, String)],
    ) -> Result<CatalogPage> {
        Self::require_enabled(addon, "catalog")?;
        let catalog = addon
            .manifest
            .catalogs
            .iter()
            .find(|c| c.media_type == media_type && c.id == catalog_id)
            .ok_or_else(|| {
                LaflixError::NotFound(format!(
                    "catalog '{media_type}/{catalog_id}' is not declared by add-on '{}'",
                    addon.id
                ))
            })?;
        Self::require_resource(addon, "catalog", media_type, catalog_id)?;

        let url = normalize::build_resource_url(
            &addon.url,
            "catalog",
            media_type,
            catalog_id,
            extra,
        );
        let value = self.get_json(&url, MAX_CATALOG_BYTES, "catalog").await?;
        normalize::catalog_page_from_value(&value, &addon.id, catalog, 0)
    }

    /// `/meta/{type}/{id}.json`. Enforces permission `"meta"` and manifest support.
    pub async fn fetch_meta(
        &self,
        addon: &InstalledAddon,
        media_type: &str,
        id: &str,
    ) -> Result<MetaDetail> {
        Self::require_enabled(addon, "meta")?;
        if media_type.trim().is_empty() || id.trim().is_empty() {
            return Err(LaflixError::InvalidInput(
                "meta request requires non-empty type and id".into(),
            ));
        }
        Self::require_resource(addon, "meta", media_type, id)?;

        let url = normalize::build_resource_url(&addon.url, "meta", media_type, id, &[]);
        let value = self.get_json(&url, MAX_META_BYTES, "meta").await?;
        let meta = value
            .get("meta")
            .filter(|v| v.is_object())
            .ok_or_else(|| {
                LaflixError::Upstream(format!(
                    "meta response from add-on '{}' is missing the 'meta' object",
                    addon.id
                ))
            })?;
        let mut detail = normalize::detail_from_value(meta, Some(&addon.id)).ok_or_else(|| {
            LaflixError::Upstream(format!(
                "meta response from add-on '{}' is missing id or name",
                addon.id
            ))
        })?;
        detail.media.addon_id = Some(addon.id.clone());
        detail.media.catalog_id = None;
        Ok(detail)
    }

    /// `/stream/{type}/{id}.json`. Enforces permission `"stream"` and manifest support.
    pub async fn fetch_streams(
        &self,
        addon: &InstalledAddon,
        media_type: &str,
        id: &str,
    ) -> Result<Vec<StremioStream>> {
        Self::require_enabled(addon, "stream")?;
        if media_type.trim().is_empty() || id.trim().is_empty() {
            return Err(LaflixError::InvalidInput(
                "stream request requires non-empty type and id".into(),
            ));
        }
        Self::require_resource(addon, "stream", media_type, id)?;

        let url = normalize::build_resource_url(&addon.url, "stream", media_type, id, &[]);
        let value = self.get_json(&url, MAX_STREAMS_BYTES, "stream").await?;
        let streams = value
            .get("streams")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                LaflixError::Upstream(format!(
                    "stream response from add-on '{}' is missing the 'streams' array",
                    addon.id
                ))
            })?;
        Ok(streams
            .iter()
            .filter_map(StremioStream::from_value)
            .take(MAX_STREAMS)
            .collect())
    }

    /// `/subtitles/{type}/{id}/{extra}.json`. Enforces permission `"subtitles"`.
    pub async fn fetch_subtitles(
        &self,
        addon: &InstalledAddon,
        media_type: &str,
        id: &str,
        extra: &[(String, String)],
    ) -> Result<Vec<SubtitleRef>> {
        Self::require_enabled(addon, "subtitles")?;
        if media_type.trim().is_empty() || id.trim().is_empty() {
            return Err(LaflixError::InvalidInput(
                "subtitle request requires non-empty type and id".into(),
            ));
        }
        Self::require_resource(addon, "subtitles", media_type, id)?;

        let url = normalize::build_resource_url(&addon.url, "subtitles", media_type, id, extra);
        let value = self.get_json(&url, MAX_SUBTITLES_BYTES, "subtitles").await?;
        if !value.get("subtitles").map(Value::is_array).unwrap_or(false) {
            return Err(LaflixError::Upstream(format!(
                "subtitle response from add-on '{}' is missing the 'subtitles' array",
                addon.id
            )));
        }
        Ok(parse_subtitle_refs(Some(&value)))
    }

    /// `/addon_catalog/{type}/{id}.json` — registry listings from this add-on.
    pub async fn fetch_addon_catalog(
        &self,
        addon: &InstalledAddon,
        media_type: &str,
        id: &str,
    ) -> Result<Vec<RegistryAddon>> {
        Self::require_enabled(addon, "addon_catalog")?;
        if media_type.trim().is_empty() || id.trim().is_empty() {
            return Err(LaflixError::InvalidInput(
                "addon_catalog request requires non-empty type and id".into(),
            ));
        }
        Self::require_resource(addon, "addon_catalog", media_type, id)?;

        let url =
            normalize::build_resource_url(&addon.url, "addon_catalog", media_type, id, &[]);
        let value = self
            .get_json(&url, MAX_ADDON_CATALOG_BYTES, "addon_catalog")
            .await?;
        let entries = value
            .get("addons")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                LaflixError::Upstream(format!(
                    "addon_catalog response from add-on '{}' is missing the 'addons' array",
                    addon.id
                ))
            })?;

        let source = id.trim().to_ascii_lowercase();
        let mut out: Vec<RegistryAddon> = Vec::new();
        let mut seen_urls: HashSet<String> = HashSet::new();
        for entry in entries {
            if out.len() >= MAX_ADDON_CATALOG_ENTRIES {
                break;
            }
            let Some(obj) = entry.as_object() else {
                continue;
            };
            if let Some(transport) = obj.get("transportName").and_then(Value::as_str) {
                let t = transport.trim();
                if !t.is_empty() && !t.eq_ignore_ascii_case("http") && !t.eq_ignore_ascii_case("https") {
                    continue;
                }
            }
            let Some(transport_url) = obj
                .get("transportUrl")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let Ok(manifest_url) = normalize::normalize_manifest_url(transport_url) else {
                continue;
            };
            if !seen_urls.insert(manifest_url.clone()) {
                continue;
            }
            let Some(manifest) = obj
                .get("manifest")
                .and_then(normalize::parse_listing_manifest)
            else {
                continue;
            };
            let mut catalogs: Vec<String> = Vec::new();
            for cat in &manifest.catalogs {
                if !catalogs.contains(&cat.id) {
                    catalogs.push(cat.id.clone());
                }
            }
            out.push(RegistryAddon {
                id: manifest.id.clone(),
                name: manifest.name.clone(),
                version: manifest.version.clone(),
                description: manifest.description.clone(),
                logo: manifest.logo.clone(),
                manifest_url,
                resources: manifest.resource_names(),
                types: manifest.types.clone(),
                catalogs,
                installed: false,
                installed_enabled: None,
                source: source.clone(),
                reachable: true,
                error: None,
            });
        }
        Ok(out)
    }

    /// Live registry for the Add-on Store "Browse" tab: the curated verified
    /// public manifests plus `addon_catalog` listings from installed add-ons.
    /// Every entry is checked by fetching its manifest (concurrently, bounded);
    /// `reachable` is true only when that fetch succeeded. No fabricated entries.
    pub async fn registry(&self, installed: &[InstalledAddon]) -> Result<Vec<RegistryAddon>> {
        #[derive(Clone)]
        struct Candidate {
            manifest_url: String,
            source: String,
        }

        let mut candidates: Vec<Candidate> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        for url in CURATED_REGISTRY_URLS {
            if let Ok(normalized) = normalize::normalize_manifest_url(url) {
                if seen.insert(normalized.clone()) {
                    candidates.push(Candidate {
                        manifest_url: normalized,
                        source: "curated".to_string(),
                    });
                }
            }
        }

        // Collect `addon_catalog` listings from enabled installed add-ons.
        let mut pairs: Vec<(InstalledAddon, String, String)> = Vec::new();
        for addon in installed {
            if pairs.len() >= REGISTRY_MAX_CATALOG_CALLS {
                break;
            }
            if !addon.enabled
                || !addon.permissions.network
                || !addon.permissions.permits_resource("addon_catalog")
                || !addon.manifest.has_resource("addon_catalog")
            {
                continue;
            }
            let mut local_seen: HashSet<(String, String)> = HashSet::new();
            let mut taken = 0usize;
            for cat in &addon.manifest.addon_catalogs {
                if taken >= REGISTRY_MAX_CATALOGS_PER_ADDON || pairs.len() >= REGISTRY_MAX_CATALOG_CALLS {
                    break;
                }
                let key = (cat.media_type.clone(), cat.id.clone());
                if local_seen.insert(key) {
                    pairs.push((addon.clone(), cat.media_type.clone(), cat.id.clone()));
                    taken += 1;
                }
            }
        }

        let listings: Vec<(String, String)> = if pairs.is_empty() {
            Vec::new()
        } else {
            let groups: Vec<Vec<(String, String)>> = stream::iter(pairs)
                .map(|(addon, media_type, id)| async move {
                    let result = self.fetch_addon_catalog(&addon, &media_type, &id).await;
                    match result {
                        Ok(entries) => entries
                            .into_iter()
                            .map(|e| (e.manifest_url, e.source))
                            .collect::<Vec<_>>(),
                        Err(err) => {
                            tracing::debug!(
                                addon = %addon.id,
                                media_type = %media_type,
                                id = %id,
                                error = %err,
                                "addon_catalog listing failed during registry build"
                            );
                            Vec::new()
                        }
                    }
                })
                .buffer_unordered(REGISTRY_CONCURRENCY)
                .collect()
                .await;
            groups.into_iter().flatten().collect()
        };

        // Official before community before anything else so the 60-entry cap
        // never crowds out the primary catalogs.
        let mut official: Vec<(String, String)> = Vec::new();
        let mut community: Vec<(String, String)> = Vec::new();
        let mut other: Vec<(String, String)> = Vec::new();
        for (url, source) in listings {
            match source.as_str() {
                "official" => official.push((url, source)),
                "community" => community.push((url, source)),
                _ => other.push((url, source)),
            }
        }
        for bucket in [&mut official, &mut community, &mut other] {
            bucket.sort_by(|a, b| a.0.cmp(&b.0));
            for (url, source) in bucket.drain(..) {
                if candidates.len() >= MAX_REGISTRY_ENTRIES {
                    break;
                }
                if seen.insert(url.clone()) {
                    candidates.push(Candidate {
                        manifest_url: url,
                        source,
                    });
                }
            }
        }

        // Verify every candidate by fetching its live manifest. Failures are
        // dropped: the store never lists an add-on it could not verify.
        let verified: Vec<(Candidate, Option<AddonManifest>)> = stream::iter(candidates)
            .map(|candidate| async move {
                let manifest = match self.fetch_manifest(&candidate.manifest_url).await {
                    Ok(m) => Some(m),
                    Err(err) => {
                        tracing::debug!(
                            manifest_url = %candidate.manifest_url,
                            error = %err,
                            "registry candidate failed live manifest verification"
                        );
                        None
                    }
                };
                (candidate, manifest)
            })
            .buffer_unordered(REGISTRY_CONCURRENCY)
            .collect()
            .await;

        let source_rank = |source: &str| -> u8 {
            match source {
                "curated" => 0,
                "official" => 1,
                "community" => 2,
                _ => 3,
            }
        };

        let mut out: Vec<RegistryAddon> = Vec::new();
        for (candidate, manifest) in verified {
            let Some(manifest) = manifest else {
                continue;
            };
            let matched = installed.iter().find(|a| {
                a.id == manifest.id
                    || normalize::normalize_manifest_url(&a.manifest_url)
                        .map(|u| u == candidate.manifest_url)
                        .unwrap_or(false)
            });
            let mut catalogs: Vec<String> = Vec::new();
            for cat in &manifest.catalogs {
                if !catalogs.contains(&cat.id) {
                    catalogs.push(cat.id.clone());
                }
            }
            out.push(RegistryAddon {
                id: manifest.id.clone(),
                name: manifest.name.clone(),
                version: manifest.version.clone(),
                description: manifest.description.clone(),
                logo: manifest.logo.clone(),
                manifest_url: candidate.manifest_url,
                resources: manifest.resource_names(),
                types: manifest.types.clone(),
                catalogs,
                installed: matched.is_some(),
                installed_enabled: matched.map(|a| a.enabled),
                source: candidate.source,
                reachable: true,
                error: None,
            });
        }

        out.sort_by(|a, b| {
            source_rank(&a.source)
                .cmp(&source_rank(&b.source))
                .then_with(|| a.source.cmp(&b.source))
                .then_with(|| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                })
                .then_with(|| a.manifest_url.cmp(&b.manifest_url))
        });
        out.truncate(MAX_REGISTRY_ENTRIES);
        Ok(out)
    }
}

/// Prefix an error's message with the resource being fetched while keeping the
/// error variant (so callers can still branch on `code()`/`status()`).
fn prefix_error(err: LaflixError, what: &str) -> LaflixError {
    let msg = format!("{what}: {err}");
    match err {
        LaflixError::NotFound(_) => LaflixError::NotFound(msg),
        LaflixError::InvalidInput(_) => LaflixError::InvalidInput(msg),
        LaflixError::Validation(_) => LaflixError::Validation(msg),
        LaflixError::Network(_) => LaflixError::Network(msg),
        LaflixError::BlockedUrl(_) => LaflixError::BlockedUrl(msg),
        LaflixError::PermissionDenied(_) => LaflixError::PermissionDenied(msg),
        LaflixError::Unavailable(_) => LaflixError::Unavailable(msg),
        LaflixError::Timeout(_) => LaflixError::Timeout(msg),
        LaflixError::Upstream(_) => LaflixError::Upstream(msg),
        LaflixError::Database(_) => LaflixError::Database(msg),
        LaflixError::Io(_) => LaflixError::Io(msg),
        LaflixError::Conflict(_) => LaflixError::Conflict(msg),
        LaflixError::Unauthorized(_) => LaflixError::Unauthorized(msg),
        LaflixError::Unsupported(_) => LaflixError::Unsupported(msg),
        LaflixError::Other(_) => LaflixError::Other(msg),
    }
}
