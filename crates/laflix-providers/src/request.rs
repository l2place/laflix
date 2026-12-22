use async_trait::async_trait;
use laflix_core::{Result, StreamCandidate};

/// Everything a provider needs to look up sources for one title/episode.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProviderRequest {
    /// Stremio/LAFLIX media type, e.g. `movie`, `series`, `anime`, `tv`, `channel`.
    pub media_type: String,
    /// Primary identifier for the title (IMDb id, Stremio series id, add-on id, ...).
    pub media_id: String,
    pub title: String,
    pub year: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub imdb_id: Option<String>,
}

/// One source of stream candidates. Implementations must be cheap to share
/// across requests (`Send + Sync`) and must never panic on bad provider data.
#[async_trait]
pub trait StreamProvider: Send + Sync {
    /// Stable machine id: `"addons"` or the configured `ProviderRecord::id`.
    fn id(&self) -> &str;
    /// Human readable provider name shown in the UI.
    fn name(&self) -> &str;
    /// `"addon"`, `"direct_url"` or `"local_library"`.
    fn kind(&self) -> &str;
    async fn resolve(&self, req: &ProviderRequest) -> Result<Vec<StreamCandidate>>;
}
