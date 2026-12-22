//! Stremio-compatible add-on protocol for LAFLIX.
//!
//! - [`StremioClient`]: SSRF-guarded HTTP client for manifests and resources
//! - [`AddonManager`]: persisted install / enable / permission / health state
//! - [`AddonStore`] + [`MemoryAddonStore`]: persistence boundary and test store
//! - [`StremioStream`]: raw stream object consumed by `laflix-providers`
//! - [`normalize`]: untrusted JSON → `laflix-core` models
//!
//! Nothing fetched from an add-on is ever executed; only JSON is parsed, with
//! hard byte caps and bounded list sizes.

pub mod normalize;

mod client;
mod manager;
mod net;
mod store;
mod stream;

pub use client::{
    StremioClient, CURATED_REGISTRY_URLS, MAX_ADDON_CATALOG_BYTES, MAX_ADDON_CATALOG_ENTRIES,
    MAX_CATALOG_BYTES, MAX_MANIFEST_BYTES, MAX_META_BYTES, MAX_REGISTRY_ENTRIES,
    MAX_STREAMS_BYTES, MAX_SUBTITLES_BYTES,
};
pub use manager::AddonManager;
pub use store::{AddonStore, MemoryAddonStore};
pub use stream::{StremioStream, MAX_STREAMS, MAX_SUBTITLE_REFS};

/// Re-exported for callers that configure add-on permissions/health without
/// importing `laflix-core` directly.
pub use laflix_core::{
    AddonConfigUpdate, AddonHealth, AddonManifest, AddonPermissions, AddonStatus, InstalledAddon,
    RegistryAddon,
};
