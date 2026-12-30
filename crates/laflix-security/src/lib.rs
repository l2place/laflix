use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use futures::StreamExt;
use laflix_core::{LaflixError, Result};
use serde::de::DeserializeOwned;
use url::Url;

const MAX_REDIRECTS: usize = 5;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct Fetched {
    pub bytes: Vec<u8>,
    pub final_url: Url,
    pub content_type: Option<String>,
}

/// HTTP client for add-on traffic. When `allow_local` is false, every hop is
/// resolved first and rejected if any candidate address is non-public, and the
/// connection is pinned to the checked addresses (no second DNS lookup).
#[derive(Debug, Clone)]
pub struct HttpClient {
    allow_local: bool,
}

impl HttpClient {
    pub fn new(allow_local: bool) -> Self {
        Self { allow_local }
    }

    pub async fn get_bytes(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>> {
        Ok(self.get(url, max_bytes).await?.bytes)
    }

    pub async fn get_json<T: DeserializeOwned>(&self, url: &str, max_bytes: usize) -> Result<T> {
        let fetched = self.get(url, max_bytes).await?;
        serde_json::from_slice(&fetched.bytes)
            .map_err(|err| LaflixError::Network(format!("invalid JSON from {url}: {err}")))
    }

    pub async fn get(&self, url: &str, max_bytes: usize) -> Result<Fetched> {
        let mut current = Url::parse(url)
            .map_err(|err| LaflixError::Network(format!("invalid URL {url}: {err}")))?;

        for hop in 0..=MAX_REDIRECTS {
            validate_scheme(&current)?;
            let client = self.build_client(&current).await?;
            let response = client.get(current.clone()).send().await.map_err(|err| {
                LaflixError::Network(format!("request to {current} failed: {err}"))
            })?;

            if response.status().is_redirection() {
                if hop == MAX_REDIRECTS {
                    return Err(LaflixError::Network(format!(
                        "too many redirects starting at {url}"
                    )));
                }
                let location = response
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .ok_or_else(|| LaflixError::Network("redirect without Location".into()))?;
                let next = current
                    .join(location)
                    .map_err(|err| LaflixError::Network(format!("bad redirect target: {err}")))?;
                if current.scheme() == "https" && next.scheme() != "https" {
                    return Err(LaflixError::Blocked(format!(
                        "refused HTTPS to HTTP downgrade at {next}"
                    )));
                }
                current = next;
                continue;
            }

            if !response.status().is_success() {
                return Err(LaflixError::Network(format!(
                    "{current} returned HTTP {}",
                    response.status().as_u16()
                )));
            }

            if let Some(length) = response.content_length() {
                if length > max_bytes as u64 {
                    return Err(LaflixError::TooLarge(format!(
                        "{current} announced {length} bytes (limit {max_bytes})"
                    )));
                }
            }

            let content_type = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string);

            let mut bytes = Vec::new();
            let mut stream = response.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|err| {
                    LaflixError::Network(format!("reading {current} failed: {err}"))
                })?;
                if bytes.len() + chunk.len() > max_bytes {
                    return Err(LaflixError::TooLarge(format!(
                        "{current} exceeded {max_bytes} bytes"
                    )));
                }
                bytes.extend_from_slice(&chunk);
            }

            return Ok(Fetched {
                bytes,
                final_url: current,
                content_type,
            });
        }

        Err(LaflixError::Network(format!("redirect loop for {url}")))
    }

    async fn build_client(&self, url: &Url) -> Result<reqwest::Client> {
        let host = url
            .host_str()
            .ok_or_else(|| LaflixError::Network(format!("URL has no host: {url}")))?
            .to_string();
        let port = url
            .port_or_known_default()
            .ok_or_else(|| LaflixError::Network(format!("URL has no port: {url}")))?;

        let mut builder = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .user_agent(concat!("LAFLIX/", env!("CARGO_PKG_VERSION")))
            .no_proxy();

        if !self.allow_local {
            if host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost") {
                return Err(LaflixError::Blocked(format!("local hostname {host}")));
            }
            let addresses: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), port))
                .await
                .map_err(|err| {
                    LaflixError::Network(format!("DNS lookup for {host} failed: {err}"))
                })?
                .collect();
            if addresses.is_empty() {
                return Err(LaflixError::Network(format!(
                    "DNS lookup for {host} returned no addresses"
                )));
            }
            for address in &addresses {
                if is_blocked_ip(address.ip()) {
                    return Err(LaflixError::Blocked(format!(
                        "{host} resolves to non-public address {}",
                        address.ip()
                    )));
                }
            }
            builder = builder.resolve_to_addrs(&host, &addresses);
        }

        builder
            .build()
            .map_err(|err| LaflixError::Network(format!("could not build HTTP client: {err}")))
    }
}

fn validate_scheme(url: &Url) -> Result<()> {
    match url.scheme() {
        "http" | "https" => Ok(()),
        other => Err(LaflixError::Blocked(format!(
            "scheme {other} is not allowed for add-on requests"
        ))),
    }
}

/// Validates a playback URL returned by a stream add-on before it is handed to
/// FFmpeg: only http/https, no embedded credentials, no port 0, and (unless the
/// user opted in to local-network add-ons) a hostname that resolves exclusively
/// to public addresses. FFmpeg resolves independently, so this does not pin
/// the connection the way the add-on HTTP client does.
pub async fn validate_stream_url(input: &str, allow_local: bool) -> Result<Url> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(LaflixError::Blocked("empty stream URL".into()));
    }
    let url = Url::parse(trimmed)
        .map_err(|err| LaflixError::Blocked(format!("invalid stream URL: {err}")))?;
    match url.scheme() {
        "http" | "https" => {}
        other => {
            return Err(LaflixError::Blocked(format!(
                "stream URL scheme {other} is not allowed"
            )))
        }
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(LaflixError::Blocked(
            "stream URL must not embed credentials".into(),
        ));
    }
    if url.port() == Some(0) {
        return Err(LaflixError::Blocked("stream URL uses port 0".into()));
    }
    let host = url
        .host_str()
        .ok_or_else(|| LaflixError::Blocked("stream URL has no host".into()))?
        .to_string();
    let port = url.port_or_known_default().unwrap_or(80);
    if !allow_local {
        if host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost") {
            return Err(LaflixError::Blocked(format!("local hostname {host}")));
        }
        let addresses: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), port))
            .await
            .map_err(|err| LaflixError::Network(format!("DNS lookup for {host} failed: {err}")))?
            .collect();
        if addresses.is_empty() {
            return Err(LaflixError::Network(format!(
                "DNS lookup for {host} returned no addresses"
            )));
        }
        for address in addresses {
            if is_blocked_ip(address.ip()) {
                return Err(LaflixError::Blocked(format!(
                    "{host} resolves to non-public address {}",
                    address.ip()
                )));
            }
        }
    }
    Ok(url)
}

/// True for addresses that must not be reachable from add-on fetches: loopback,
/// RFC1918, link-local, CGNAT, multicast, benchmarking, documentation, reserved.
pub fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_blocked_v4(v4);
            }
            let first = v6.segments()[0];
            let second = v6.segments()[1];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (first & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (first & 0xffc0) == 0xfe80 // link-local fe80::/10
                || (first == 0x2001 && second == 0x0db8) // documentation
                || (first == 0x0100 && second == 0 && v6.segments()[2] == 0 && v6.segments()[3] == 0)
                || (first == 0x2002) // 6to4 embeds a v4 address; block conservatively
        }
    }
}

fn is_blocked_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_multicast()
        || ip.is_unspecified()
        || a == 0
        || (a == 100 && (64..=127).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 192 && b == 0 && c == 2)
        || (a == 198 && (b == 18 || b == 19))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113)
        || a >= 240
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_private_and_special_ranges() {
        for raw in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.5.4",
            "192.168.1.1",
            "169.254.10.2",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "198.18.0.1",
            "203.0.113.5",
            "::1",
            "::",
            "fe80::1",
            "fd00::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
        ] {
            let ip: IpAddr = raw.parse().unwrap();
            assert!(is_blocked_ip(ip), "{raw} should be blocked");
        }
    }

    #[tokio::test]
    async fn validates_stream_urls() {
        assert!(validate_stream_url("file:///C:/Windows/win.ini", false)
            .await
            .is_err());
        assert!(validate_stream_url("pipe:0", false).await.is_err());
        assert!(
            validate_stream_url("http://user:pass@example.com/a.mp4", false)
                .await
                .is_err()
        );
        assert!(validate_stream_url("http://127.0.0.1:8080/a.mp4", false)
            .await
            .is_err());
        assert!(validate_stream_url("http://localhost/a.mp4", false)
            .await
            .is_err());
        assert!(validate_stream_url("http://127.0.0.1:8080/a.mp4", true)
            .await
            .is_ok());
        assert!(validate_stream_url("https://example.com/a.mp4", true)
            .await
            .is_ok());
    }

    #[test]
    fn allows_public_addresses() {
        for raw in [
            "1.1.1.1",
            "8.8.8.8",
            "93.184.216.34",
            "2606:4700:4700::1111",
        ] {
            let ip: IpAddr = raw.parse().unwrap();
            assert!(!is_blocked_ip(ip), "{raw} should be allowed");
        }
    }
}
