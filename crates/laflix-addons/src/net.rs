//! Thin adapter over `laflix-security`: one guarded HTTP client builder and a
//! capped GET that re-validates the URL (DNS-aware) before every request.

use std::time::Duration;

use laflix_core::Result;
use laflix_security::{build_http_client, fetch_limited_bytes, validate_url_resolved, UrlPolicy};

fn policy(allow_local_network: bool) -> UrlPolicy {
    UrlPolicy {
        allow_private_network: allow_local_network,
    }
}

pub(crate) fn build_client(timeout: Duration, allow_local_network: bool) -> Result<reqwest::Client> {
    build_http_client(policy(allow_local_network), timeout)
}

/// GET `url` and return at most `max_bytes` of body. URL policy is validated
/// (including DNS resolution when private networks are blocked) before the
/// request; redirects are re-validated by the guarded client; non-2xx status
/// is `Upstream`, oversized bodies are rejected before buffering past the cap.
pub(crate) async fn fetch_limited(
    http: &reqwest::Client,
    url: &str,
    max_bytes: usize,
    allow_local_network: bool,
) -> Result<Vec<u8>> {
    let policy = policy(allow_local_network);
    let validated = validate_url_resolved(url, &policy).await?;
    let (bytes, _content_type) = fetch_limited_bytes(http, &validated, &policy, max_bytes).await?;
    Ok(bytes)
}
