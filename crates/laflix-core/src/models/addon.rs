use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A single entry in a Stremio manifest's `resources` array. Stremio allows
/// either a bare name (`"catalog"`) or an object (`{ "name": "catalog",
/// "types": ["movie"], "idPrefixes": ["tt"] }`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum ManifestResource {
    Name(String),
    Full {
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        types: Vec<String>,
        #[serde(default, rename = "idPrefixes", skip_serializing_if = "Vec::is_empty")]
        id_prefixes: Vec<String>,
    },
}

impl ManifestResource {
    pub fn name(&self) -> &str {
        match self {
            Self::Name(n) => n,
            Self::Full { name, .. } => name,
        }
    }

    pub fn allows_type(&self, media_type: &str) -> bool {
        match self {
            Self::Name(_) => true,
            Self::Full { types, .. } => {
                types.is_empty() || types.iter().any(|t| t == media_type || t == "all")
            }
        }
    }

    pub fn allows_id(&self, id: &str) -> bool {
        match self {
            Self::Name(_) => true,
            Self::Full { id_prefixes, .. } => {
                id_prefixes.is_empty() || id_prefixes.iter().any(|p| id.starts_with(p))
            }
        }
    }
}

/// Extra parameter inside a catalog definition. Either `"search"` or
/// `{ "name": "genre", "options": [...], "isRequired": true }`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum CatalogExtra {
    Name(String),
    Full {
        name: String,
        #[serde(default)]
        options: Option<Vec<String>>,
        #[serde(default, rename = "isRequired")]
        is_required: Option<bool>,
        #[serde(default, rename = "optionsLimit")]
        options_limit: Option<u32>,
    },
}

impl CatalogExtra {
    pub fn name(&self) -> &str {
        match self {
            Self::Name(n) => n,
            Self::Full { name, .. } => name,
        }
    }

    pub fn option_values(&self) -> Option<&[String]> {
        match self {
            Self::Name(_) => None,
            Self::Full { options, .. } => options.as_deref(),
        }
    }
}

/// Catalog entry inside a manifest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ManifestCatalog {
    #[serde(rename = "type")]
    pub media_type: String,
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub genres: Option<Vec<String>>,
    #[serde(default)]
    pub extra: Vec<CatalogExtra>,
    #[serde(default)]
    pub extra_supported: Vec<String>,
    #[serde(default)]
    pub extra_required: Vec<String>,
}

impl ManifestCatalog {
    pub fn display_name(&self) -> String {
        self.name.clone().unwrap_or_else(|| self.id.clone())
    }

    /// Every extra parameter name this catalog understands (legacy
    /// `extraSupported` plus the modern `extra` array).
    pub fn supported_extras(&self) -> Vec<String> {
        let mut out: Vec<String> = self.extra.iter().map(|e| e.name().to_string()).collect();
        for name in &self.extra_supported {
            if !out.contains(name) {
                out.push(name.clone());
            }
        }
        out
    }

    pub fn supports_extra(&self, name: &str) -> bool {
        self.supported_extras().iter().any(|e| e == name)
    }

    pub fn extra_options(&self, name: &str) -> Vec<String> {
        self.extra
            .iter()
            .find(|e| e.name() == name)
            .and_then(|e| e.option_values())
            .map(|o| o.to_vec())
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ManifestBehaviorHints {
    #[serde(default)]
    pub adult: Option<bool>,
    #[serde(default)]
    pub p2p: Option<bool>,
    #[serde(default)]
    pub configurable: Option<bool>,
    #[serde(default)]
    pub configuration_required: Option<bool>,
}

/// Optional configuration field advertised by a manifest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ManifestConfigField {
    pub key: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub required: Option<bool>,
}

/// Parsed Stremio-compatible add-on manifest. Unknown fields are ignored so
/// newer protocol additions do not break installation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AddonManifest {
    pub id: String,
    pub version: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub logo: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub resources: Vec<ManifestResource>,
    #[serde(default)]
    pub types: Vec<String>,
    #[serde(default)]
    pub catalogs: Vec<ManifestCatalog>,
    #[serde(default)]
    pub id_prefixes: Vec<String>,
    #[serde(default)]
    pub addon_catalogs: Vec<ManifestCatalog>,
    #[serde(default)]
    pub behavior_hints: ManifestBehaviorHints,
    /// Manifests in the wild use either an array of fields or an object keyed
    /// by name; `Value` keeps parsing tolerant, the add-on manager normalizes.
    #[serde(default)]
    pub config: Option<Value>,
    #[serde(default)]
    pub contact_email: Option<String>,
}

impl AddonManifest {
    /// Resource names this manifest declares, e.g. `catalog`, `meta`.
    pub fn resource_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for r in &self.resources {
            if !names.contains(&r.name().to_string()) {
                names.push(r.name().to_string());
            }
        }
        names
    }

    pub fn has_resource(&self, name: &str) -> bool {
        self.resources.iter().any(|r| r.name() == name)
    }

    pub fn resource_for(&self, name: &str) -> Option<&ManifestResource> {
        self.resources.iter().find(|r| r.name() == name)
    }

    pub fn supports_type(&self, media_type: &str) -> bool {
        self.types.is_empty() || self.types.iter().any(|t| t == media_type)
    }

    pub fn supports_id(&self, id: &str) -> bool {
        self.id_prefixes.is_empty() || self.id_prefixes.iter().any(|p| id.starts_with(p))
    }

    pub fn supports_resource(&self, name: &str, media_type: &str, id: &str) -> bool {
        self.resource_for(name)
            .map(|r| r.allows_type(media_type) && r.allows_id(id))
            .unwrap_or(false)
    }

    /// Normalized config fields regardless of whether the manifest used the
    /// array form or an object map.
    pub fn config_fields(&self) -> Vec<ManifestConfigField> {
        match &self.config {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|item| serde_json::from_value::<ManifestConfigField>(item.clone()).ok())
                .collect(),
            Some(Value::Object(map)) => map
                .iter()
                .filter_map(|(key, value)| {
                    let mut obj = value.as_object().cloned().unwrap_or_default();
                    obj.entry("key".to_string()).or_insert(Value::String(key.clone()));
                    serde_json::from_value::<ManifestConfigField>(Value::Object(obj)).ok()
                })
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// Resources an add-on may call, used by the permission manager. Network is a
/// hard prerequisite for add-on access; resources can be individually revoked.
pub const ADDON_RESOURCES: [&str; 5] = ["catalog", "meta", "stream", "subtitles", "addon_catalog"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AddonPermissions {
    pub network: bool,
    /// Empty means "all resources the manifest declares".
    #[serde(default)]
    pub allowed_resources: Vec<String>,
}

impl Default for AddonPermissions {
    fn default() -> Self {
        Self {
            network: true,
            allowed_resources: Vec::new(),
        }
    }
}

impl AddonPermissions {
    pub fn permits_resource(&self, resource: &str) -> bool {
        self.network
            && (self.allowed_resources.is_empty()
                || self.allowed_resources.iter().any(|r| r == resource))
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AddonStatus {
    Connected,
    Degraded,
    Unreachable,
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledAddon {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: Option<String>,
    pub logo: Option<String>,
    pub background: Option<String>,
    /// Base URL (manifest URL without `/manifest.json`), e.g. `https://v3-cinemeta.strem.io`.
    pub url: String,
    pub manifest_url: String,
    pub manifest: AddonManifest,
    pub enabled: bool,
    pub status: AddonStatus,
    pub last_error: Option<String>,
    pub last_checked_at: Option<DateTime<Utc>>,
    pub installed_at: DateTime<Utc>,
    pub permissions: AddonPermissions,
    pub config: Map<String, Value>,
    /// True when the installed manifest URL differs from the original install URL
    /// (e.g. after the user pasted a configured URL).
    pub configured_url: Option<String>,
}

impl InstalledAddon {
    pub fn is_operational(&self) -> bool {
        self.enabled && self.status != AddonStatus::Unreachable && self.permissions.network
    }
}

/// Health-check result for one add-on.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AddonHealth {
    pub addon_id: String,
    pub healthy: bool,
    pub status: AddonStatus,
    pub manifest_version: Option<String>,
    pub installed_version: String,
    pub update_available: bool,
    pub latency_ms: Option<u64>,
    pub error: Option<String>,
    pub checked_at: DateTime<Utc>,
}

/// Registry entry for the Add-on Store. Entries come from live sources only:
/// either the curated list of verified public manifest URLs or `addon_catalog`
/// resources served by installed add-ons.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RegistryAddon {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: Option<String>,
    pub logo: Option<String>,
    pub manifest_url: String,
    pub resources: Vec<String>,
    pub types: Vec<String>,
    pub catalogs: Vec<String>,
    pub installed: bool,
    pub installed_enabled: Option<bool>,
    /// `official` | `community` | `curated`
    pub source: String,
    pub reachable: bool,
    pub error: Option<String>,
}

/// Client-supplied add-on configuration update.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonConfigUpdate {
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub permissions: Option<AddonPermissions>,
    #[serde(default)]
    pub config: Option<Map<String, Value>>,
}
