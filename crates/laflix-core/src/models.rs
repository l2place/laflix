use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

fn value_to_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn de_opt_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(value.as_ref().and_then(value_to_string))
}

fn de_string_list<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(value_to_string)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(s)) => s
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        Some(other) => value_to_string(&other).into_iter().collect(),
        None => Vec::new(),
    })
}

fn de_opt_u32<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::Number(n)) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        Some(Value::String(s)) => s.trim().parse::<u32>().ok(),
        _ => None,
    })
}

/// Stremio add-on resource references can be a plain string or a detailed
/// object. Both forms appear in the wild.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ResourceRef {
    Name(String),
    Detailed {
        name: String,
        #[serde(default)]
        types: Option<Vec<String>>,
        #[serde(default, rename = "idPrefixes")]
        id_prefixes: Option<Vec<String>>,
    },
}

impl ResourceRef {
    pub fn name(&self) -> &str {
        match self {
            Self::Name(name) => name,
            Self::Detailed { name, .. } => name,
        }
    }

    pub fn types(&self) -> Option<&[String]> {
        match self {
            Self::Name(_) => None,
            Self::Detailed { types, .. } => types.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CatalogExtra {
    pub name: String,
    #[serde(rename = "isRequired")]
    pub is_required: bool,
    pub options: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CatalogDescriptor {
    #[serde(rename = "type")]
    pub media_type: String,
    pub id: String,
    pub name: Option<String>,
    pub extra: Vec<CatalogExtra>,
    #[serde(rename = "pageSize")]
    pub page_size: Option<u32>,
}

impl CatalogDescriptor {
    pub fn supports_search(&self) -> bool {
        self.extra.iter().any(|extra| extra.name == "search")
    }

    pub fn display_name(&self) -> String {
        self.name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| title_case_id(&self.id))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AddonCatalogDescriptor {
    #[serde(rename = "type")]
    pub media_type: String,
    pub id: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub logo: Option<String>,
    pub background: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Manifest {
    pub id: String,
    pub version: String,
    pub name: String,
    pub description: Option<String>,
    pub logo: Option<String>,
    pub background: Option<String>,
    pub resources: Vec<ResourceRef>,
    pub types: Vec<String>,
    pub catalogs: Vec<CatalogDescriptor>,
    #[serde(rename = "idPrefixes")]
    pub id_prefixes: Option<Vec<String>>,
    #[serde(rename = "addonCatalogs")]
    pub addon_catalogs: Vec<AddonCatalogDescriptor>,
    #[serde(rename = "behaviorHints")]
    pub behavior_hints: Option<Value>,
}

impl Manifest {
    pub fn supports_resource(&self, resource: &str, media_type: &str) -> bool {
        self.resources.iter().any(|item| {
            if item.name() != resource {
                return false;
            }
            match item.types() {
                Some(types) => types.iter().any(|t| t == media_type),
                None => self.types.is_empty() || self.types.iter().any(|t| t == media_type),
            }
        })
    }

    pub fn supports_resource_any(&self, resource: &str) -> bool {
        self.resources.iter().any(|item| item.name() == resource)
    }

    pub fn supports_type(&self, media_type: &str) -> bool {
        self.types.is_empty() || self.types.iter().any(|t| t == media_type)
    }

    pub fn catalogs_for(&self, media_type: &str) -> Vec<&CatalogDescriptor> {
        self.catalogs
            .iter()
            .filter(|catalog| catalog.media_type == media_type)
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MetaPreview {
    pub id: String,
    #[serde(rename = "type")]
    pub media_type: String,
    pub name: String,
    #[serde(deserialize_with = "de_opt_string")]
    pub poster: Option<String>,
    #[serde(rename = "posterShape")]
    pub poster_shape: Option<String>,
    pub background: Option<String>,
    pub logo: Option<String>,
    #[serde(deserialize_with = "de_opt_string")]
    pub description: Option<String>,
    #[serde(rename = "releaseInfo", deserialize_with = "de_opt_string")]
    pub release_info: Option<String>,
    #[serde(rename = "imdbRating", deserialize_with = "de_opt_string")]
    pub imdb_rating: Option<String>,
    #[serde(deserialize_with = "de_string_list")]
    pub genres: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Video {
    pub id: String,
    #[serde(deserialize_with = "de_opt_string")]
    pub title: Option<String>,
    #[serde(deserialize_with = "de_opt_string")]
    pub released: Option<String>,
    #[serde(deserialize_with = "de_opt_u32")]
    pub episode: Option<u32>,
    #[serde(deserialize_with = "de_opt_u32")]
    pub season: Option<u32>,
    pub thumbnail: Option<String>,
    #[serde(deserialize_with = "de_opt_string")]
    pub overview: Option<String>,
    #[serde(deserialize_with = "de_opt_string")]
    pub runtime: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MetaDetail {
    #[serde(flatten)]
    pub preview: MetaPreview,
    pub videos: Vec<Video>,
    #[serde(deserialize_with = "de_string_list")]
    pub cast: Vec<String>,
    #[serde(deserialize_with = "de_string_list")]
    pub director: Vec<String>,
    #[serde(deserialize_with = "de_opt_string")]
    pub runtime: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CatalogResponse {
    pub metas: Vec<MetaPreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MetaResponse {
    pub meta: Option<MetaDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Stream {
    pub name: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub url: Option<String>,
    #[serde(rename = "infoHash")]
    pub info_hash: Option<String>,
    #[serde(rename = "fileIdx", deserialize_with = "de_opt_u32")]
    pub file_idx: Option<u32>,
    #[serde(rename = "behaviorHints")]
    pub behavior_hints: Option<Value>,
    #[serde(rename = "externalUrl")]
    pub external_url: Option<String>,
}

impl Stream {
    pub fn display_title(&self) -> String {
        let parts: Vec<&str> = [self.name.as_deref(), self.title.as_deref()]
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if parts.is_empty() {
            if self.url.is_some() {
                "Direct stream".to_string()
            } else if self.info_hash.is_some() {
                "Torrent stream".to_string()
            } else {
                "Source".to_string()
            }
        } else {
            parts.join(" · ")
        }
    }

    /// Seed count advertised by torrent-oriented add-ons such as Torrentio
    /// (`👤 391`), or common text spellings (`Seeders: 391`).
    pub fn seeders(&self) -> Option<u32> {
        let candidates = [
            self.title.as_deref(),
            self.description.as_deref(),
            self.name.as_deref(),
        ];
        candidates
            .into_iter()
            .flatten()
            .find_map(parse_seeders_from_text)
    }

    /// File size from `behaviorHints.videoSize` (bytes) or the `💾 7.69 GB`
    /// token in the stream title/description.
    pub fn file_size_label(&self) -> Option<String> {
        if let Some(hints) = &self.behavior_hints {
            if let Some(size) = hints.get("videoSize").and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_f64().filter(|n| *n > 0.0).map(|n| n as u64))
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
            }) {
                if size > 0 {
                    return Some(format_bytes(size));
                }
            }
        }
        let candidates = [self.title.as_deref(), self.description.as_deref()];
        candidates
            .into_iter()
            .flatten()
            .find_map(parse_size_from_text)
    }

    /// Tracker/provider suffix after `⚙` (Torrentio) when present.
    pub fn provider_label(&self) -> Option<String> {
        let candidates = [self.title.as_deref(), self.description.as_deref()];
        candidates.into_iter().flatten().find_map(|text| {
            let tail = text.split('⚙').nth(1)?;
            let tail = tail.trim_start_matches('\u{fe0f}').trim();
            let line = tail.lines().next().unwrap_or("").trim();
            if line.is_empty() {
                None
            } else {
                Some(line.chars().take(40).collect())
            }
        })
    }

    pub fn quality_label(&self) -> Option<&'static str> {
        let haystack = format!(
            "{} {} {}",
            self.name.as_deref().unwrap_or(""),
            self.title.as_deref().unwrap_or(""),
            self.description.as_deref().unwrap_or("")
        )
        .to_lowercase();
        if haystack.contains("2160p") || haystack.contains("4k") || haystack.contains("uhd") {
            Some("4K")
        } else if haystack.contains("1080p") || haystack.contains("1080i") {
            Some("1080p")
        } else if haystack.contains("720p") {
            Some("720p")
        } else if haystack.contains("480p") || haystack.contains("360p") || haystack.contains("sd ")
        {
            Some("SD")
        } else {
            None
        }
    }

    pub fn quality_rank(&self) -> u8 {
        match self.quality_label() {
            Some("4K") => 4,
            Some("1080p") => 3,
            Some("720p") => 2,
            Some("SD") => 1,
            _ => 0,
        }
    }

    /// Parsed size in bytes, from `behaviorHints.videoSize` or the `💾` text token.
    pub fn size_bytes(&self) -> Option<u64> {
        if let Some(hints) = &self.behavior_hints {
            if let Some(size) = hints.get("videoSize").and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_f64().filter(|n| *n > 0.0).map(|n| n as u64))
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
            }) {
                if size > 0 {
                    return Some(size);
                }
            }
        }
        let label = self.file_size_label()?;
        parse_size_label_bytes(&label)
    }
}

fn parse_size_label_bytes(label: &str) -> Option<u64> {
    let mut parts = label.split_whitespace();
    let value = parts.next()?.replace(',', "").parse::<f64>().ok()?;
    let unit = parts.next()?.to_uppercase();
    let multiplier = match unit.as_str() {
        "B" => 1.0,
        "KB" | "KIB" => 1024.0,
        "MB" | "MIB" => 1024.0 * 1024.0,
        "GB" | "GIB" => 1024.0 * 1024.0 * 1024.0,
        "TB" | "TIB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    Some((value * multiplier) as u64)
}

fn parse_seeders_from_text(text: &str) -> Option<u32> {
    if let Some(idx) = text.find('👤') {
        let rest = &text[idx + '👤'.len_utf8()..];
        let digits: String = rest
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == ',' || *c == '_')
            .filter(|c| c.is_ascii_digit())
            .collect();
        if let Ok(value) = digits.parse::<u32>() {
            return Some(value);
        }
    }
    let lower = text.to_lowercase();
    for marker in ["seeders:", "seeders ", "seeds:", "seed:", "seed "] {
        if let Some(pos) = lower.find(marker) {
            let after = &text[pos + marker.len()..];
            let digits: String = after
                .trim_start_matches([' ', ':', '(', '\t'])
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == ',')
                .filter(|c| c.is_ascii_digit())
                .collect();
            if let Ok(value) = digits.parse::<u32>() {
                return Some(value);
            }
        }
    }
    None
}

fn parse_size_from_text(text: &str) -> Option<String> {
    let idx = text.find('💾')?;
    let rest = &text[idx + '💾'.len_utf8()..];
    let line = rest.lines().next().unwrap_or("").trim_start();
    let candidate: String = line
        .chars()
        .take_while(|c| {
            c.is_ascii_digit()
                || *c == '.'
                || *c == ' '
                || matches!(
                    c,
                    'K' | 'M' | 'G' | 'T' | 'B' | 'k' | 'm' | 'g' | 't' | 'i' | 'b'
                )
        })
        .collect();
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

/// Subtitle track returned by Stremio add-ons that expose the `subtitles` resource.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Subtitle {
    #[serde(deserialize_with = "de_opt_string")]
    pub id: Option<String>,
    #[serde(deserialize_with = "de_opt_string")]
    pub url: Option<String>,
    #[serde(deserialize_with = "de_opt_string")]
    pub lang: Option<String>,
    #[serde(deserialize_with = "de_opt_string")]
    pub title: Option<String>,
}

impl Subtitle {
    pub fn language_code(&self) -> String {
        self.lang
            .clone()
            .unwrap_or_else(|| "und".into())
            .trim()
            .to_string()
    }

    pub fn label(&self) -> String {
        let lang = self.lang.as_deref().unwrap_or("Unknown").trim();
        match self
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            Some(title) => format!("{lang} · {title}"),
            None => lang.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SubtitlesResponse {
    pub subtitles: Vec<Subtitle>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StreamResponse {
    pub streams: Vec<Stream>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InstalledAddon {
    pub manifest_url: String,
    pub manifest: Manifest,
    pub enabled: bool,
    pub installed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LibraryEntry {
    pub media_type: String,
    pub media_id: String,
    pub name: String,
    pub poster: Option<String>,
    pub background: Option<String>,
    pub kind: String,
    pub created_at: String,
}

impl LibraryEntry {
    pub fn reference(&self) -> (String, String) {
        (self.media_type.clone(), self.media_id.clone())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ProgressEntry {
    pub media_type: String,
    pub media_id: String,
    pub name: String,
    pub poster: Option<String>,
    pub position_seconds: f64,
    pub duration_seconds: Option<f64>,
    pub updated_at: String,
}

pub fn title_case_id(id: &str) -> String {
    let mut out = String::new();
    let mut capitalize = true;
    for ch in id.chars() {
        if ch == '_' || ch == '-' {
            out.push(' ');
            capitalize = true;
        } else if capitalize {
            out.extend(ch.to_uppercase());
            capitalize = false;
        } else {
            out.push(ch);
        }
    }
    out
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TorrentState {
    FetchingMetadata,
    Downloading,
    Completed,
    Stopped,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TorrentFileInfo {
    pub index: usize,
    pub name: String,
    pub length: u64,
    pub is_media: bool,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TorrentStatus {
    pub id: String,
    pub info_hash: String,
    #[serde(default)]
    pub name: Option<String>,
    pub state: TorrentState,
    #[serde(default)]
    pub files: Vec<TorrentFileInfo>,
    #[serde(default)]
    pub selected_file: Option<TorrentFileInfo>,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub progress: f32,
    pub download_speed_bps: u64,
    pub upload_speed_bps: u64,
    #[serde(default)]
    pub peers: Option<u32>,
    #[serde(default)]
    pub stream_url: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentStreamRequest {
    pub magnet: Option<String>,
    pub info_hash: Option<String>,
    pub file_index: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TorrentOptions {
    pub max_download_kbps: Option<u32>,
    pub max_upload_kbps: u32,
    pub listen_port: Option<u16>,
    pub piece_deadline_ms: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_torrentio_metadata_from_title() {
        let stream = Stream {
            name: Some("Torrentio\n4k HDR".into()),
            title: Some("Movie 2160p\nFile.name.mkv\n👤 391 💾 7.69 GB ⚙️ ThePirateBay".into()),
            info_hash: Some("abc".into()),
            ..Default::default()
        };
        assert_eq!(stream.seeders(), Some(391));
        assert_eq!(stream.file_size_label().as_deref(), Some("7.69 GB"));
        assert_eq!(stream.provider_label().as_deref(), Some("ThePirateBay"));
        assert!(stream.display_title().contains(" · "));
    }

    #[test]
    fn parses_seeders_and_video_size_hint() {
        let stream = Stream {
            title: Some("Example stream".into()),
            description: Some("Seeders: 1,204\nA nice release".into()),
            behavior_hints: Some(serde_json::json!({ "videoSize": 1_610_612_736u64 })),
            ..Default::default()
        };
        assert_eq!(stream.seeders(), Some(1204));
        assert_eq!(stream.file_size_label().as_deref(), Some("1.50 GB"));
        assert_eq!(stream.provider_label(), None);
        assert_eq!(stream.display_title(), "Example stream");
    }
}
