use serde::{Deserialize, Serialize};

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

/// Status record for an active or recently finished torrent stream.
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
    /// Localhost URL the media player should open once the selected file is
    /// browsable (may already stream progressively).
    #[serde(default)]
    pub stream_url: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

/// Request to start streaming a torrent (magnet or raw .torrent bytes via path).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentStreamRequest {
    /// Magnet URI (`magnet:?xt=urn:btih:...`).
    pub magnet: Option<String>,
    /// Info hash, if the caller already parsed one from a torrent file / stream hint.
    pub info_hash: Option<String>,
    /// Optional file index preference; `None` selects the largest media file.
    pub file_index: Option<usize>,
}

/// Options mirrored from `StreamingSettings` at request time.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TorrentOptions {
    pub max_download_kbps: Option<u32>,
    /// Always zero in LAFLIX builds (upload is compiled out); kept so callers
    /// can display the value that is actually enforced.
    pub max_upload_kbps: u32,
    pub listen_port: Option<u16>,
    pub piece_deadline_ms: u32,
}
