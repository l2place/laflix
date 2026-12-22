//! Security primitives shared across LAFLIX.
//!
//! - Local API bearer tokens and constant-time comparison.
//! - Sealing small secrets at rest with AES-256-GCM (`ring::aead`).
//! - SSRF-aware URL validation, DNS resolution checks and a guarded `reqwest` client
//!   whose redirect policy re-validates every hop.
//! - Path confinement for user-supplied relative paths and filename sanitizing.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use futures::StreamExt;
use laflix_core::{LaflixError, Result};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};
use url::{Host, Url};

const USER_AGENT: &str = "LAFLIX/0.1 (+https://github.com/l2place/laflix)";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_REDIRECTS: usize = 5;
const AEAD_TAG_LEN: usize = 16;
const SECRET_KEY_LEN: usize = 32;
const MAX_FILENAME_CHARS: usize = 120;

fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let rng = SystemRandom::new();
    let mut buf = [0u8; N];
    rng.fill(&mut buf)
        .map_err(|_| LaflixError::Other("system random number generator failed".into()))?;
    Ok(buf)
}

// ---------------------------------------------------------------------------
// Tokens and constant-time comparison
// ---------------------------------------------------------------------------

/// 32 random bytes from `ring::rand::SystemRandom`, hex encoded (64 lowercase chars).
pub fn generate_token() -> String {
    let bytes = random_bytes::<SECRET_KEY_LEN>().expect("system randomness unavailable");
    hex::encode(bytes)
}

/// Constant-time string comparison (length is inherently observable).
///
/// `ring::constant_time::verify_slices_are_equal` is deprecated in ring 0.17.14
/// (internal, no side-channel promises), so this uses a fixed-work XOR accumulator
/// whose result is passed through `black_box` to keep the comparison from being
/// folded into an early-exit `memcmp`.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (left, right) in a.iter().zip(b.iter()) {
        diff |= left ^ right;
    }
    std::hint::black_box(diff) == 0
}

// ---------------------------------------------------------------------------
// Secrets at rest
// ---------------------------------------------------------------------------

/// Loads the 32-byte sealing key from `key_path`, creating it with fresh random bytes
/// on first use. On Unix the file is created with mode 0600.
pub fn load_or_create_key(key_path: &Path) -> Result<[u8; 32]> {
    match fs::read(key_path) {
        Ok(bytes) => return key_from_bytes(key_path, &bytes),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(LaflixError::Io(format!(
                "failed to read key file {}: {err}",
                key_path.display()
            )))
        }
    }

    let key = random_bytes::<SECRET_KEY_LEN>()?;
    if let Some(parent) = key_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|err| {
                LaflixError::Io(format!(
                    "failed to create key directory {}: {err}",
                    parent.display()
                ))
            })?;
        }
    }

    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }

    match options.open(key_path) {
        Ok(mut file) => {
            file.write_all(&key).map_err(|err| {
                LaflixError::Io(format!("failed to write key file {}: {err}", key_path.display()))
            })?;
            file.sync_all().map_err(|err| {
                LaflixError::Io(format!("failed to sync key file {}: {err}", key_path.display()))
            })?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                // umask can only clear bits, but set explicitly so the file is never group/world readable.
                let _ = fs::set_permissions(key_path, fs::Permissions::from_mode(0o600));
            }
            Ok(key)
        }
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            // Another process created the key between our read and create; use theirs.
            let bytes = fs::read(key_path).map_err(|read_err| {
                LaflixError::Io(format!(
                    "failed to read key file {}: {read_err}",
                    key_path.display()
                ))
            })?;
            key_from_bytes(key_path, &bytes)
        }
        Err(err) => Err(LaflixError::Io(format!(
            "failed to create key file {}: {err}",
            key_path.display()
        ))),
    }
}

fn key_from_bytes(key_path: &Path, bytes: &[u8]) -> Result<[u8; 32]> {
    bytes.try_into().map_err(|_| {
        LaflixError::Validation(format!(
            "key file {} must contain exactly {SECRET_KEY_LEN} bytes (found {})",
            key_path.display(),
            bytes.len()
        ))
    })
}

/// Seals `plaintext` with AES-256-GCM using a fresh random 12-byte nonce.
/// Returns `base64(nonce || ciphertext || tag)`.
pub fn seal_secret(key: &[u8; 32], plaintext: &[u8], aad: &[u8]) -> Result<String> {
    let unbound = UnboundKey::new(&AES_256_GCM, key)
        .map_err(|_| LaflixError::Other("failed to initialise AES-256-GCM key".into()))?;
    let sealing_key = LessSafeKey::new(unbound);
    let nonce_bytes = random_bytes::<NONCE_LEN>()?;
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);

    let mut in_out = Vec::with_capacity(plaintext.len() + AEAD_TAG_LEN);
    in_out.extend_from_slice(plaintext);
    sealing_key
        .seal_in_place_append_tag(nonce, Aad::from(aad), &mut in_out)
        .map_err(|_| LaflixError::Other("failed to seal secret".into()))?;

    let mut token = Vec::with_capacity(NONCE_LEN + in_out.len());
    token.extend_from_slice(&nonce_bytes);
    token.extend_from_slice(&in_out);
    Ok(BASE64_STANDARD.encode(token))
}

/// Opens a token produced by [`seal_secret`]. Fails with `Validation` on malformed
/// base64, truncated input, wrong key or wrong AAD.
pub fn open_secret(key: &[u8; 32], token: &str, aad: &[u8]) -> Result<Vec<u8>> {
    let raw = BASE64_STANDARD
        .decode(token.trim())
        .map_err(|_| LaflixError::Validation("sealed secret is not valid base64".into()))?;
    if raw.len() < NONCE_LEN + AEAD_TAG_LEN {
        return Err(LaflixError::Validation(
            "sealed secret is too short to contain a nonce and tag".into(),
        ));
    }
    let (nonce_bytes, ciphertext) = raw.split_at(NONCE_LEN);
    let mut nonce_arr = [0u8; NONCE_LEN];
    nonce_arr.copy_from_slice(nonce_bytes);

    let unbound = UnboundKey::new(&AES_256_GCM, key)
        .map_err(|_| LaflixError::Validation("invalid AES-256-GCM key".into()))?;
    let opening_key = LessSafeKey::new(unbound);
    let mut in_out = ciphertext.to_vec();
    let plaintext = opening_key
        .open_in_place(Nonce::assume_unique_for_key(nonce_arr), Aad::from(aad), &mut in_out)
        .map_err(|_| LaflixError::Validation("sealed secret failed authentication".into()))?;
    Ok(plaintext.to_vec())
}

// ---------------------------------------------------------------------------
// URL / SSRF policy
// ---------------------------------------------------------------------------

/// URL and SSRF policy. `allow_private_network` is false by default so loopback,
/// RFC 1918, link-local, CGNAT, multicast, reserved and IPv6 local ranges are blocked.
#[derive(Debug, Clone, Copy)]
pub struct UrlPolicy {
    pub allow_private_network: bool,
}

impl Default for UrlPolicy {
    fn default() -> Self {
        Self { allow_private_network: false }
    }
}

/// True for addresses that must never be targeted on a private-network-blocking policy.
/// Covers 0.0.0.0/8, 10/8, 100.64/10, 127/8, 169.254/16, 172.16/12, 192.168/16,
/// 224/4, 240/4, ::, ::1, fc00::/7, fe80::/10, ff00::/8 and IPv4-mapped/compatible forms.
pub fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_forbidden_v4(v4),
        IpAddr::V6(v6) => is_forbidden_v6(v6),
    }
}

fn is_forbidden_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 0
        || o[0] == 10
        || o[0] == 127
        || (o[0] == 100 && (o[1] & 0xc0) == 64)
        || (o[0] == 169 && o[1] == 254)
        || (o[0] == 172 && (o[1] & 0xf0) == 16)
        || (o[0] == 192 && o[1] == 168)
        || o[0] >= 224
}

fn is_forbidden_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped().or_else(|| ip.to_ipv4()) {
        return is_forbidden_v4(v4);
    }
    let first = ip.segments()[0];
    ip.is_unspecified()
        || ip.is_loopback()
        || (first & 0xfe00) == 0xfc00
        || (first & 0xffc0) == 0xfe80
        || (first & 0xff00) == 0xff00
}

fn is_forbidden_hostname(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return true;
    }
    host == "localhost"
        || host.ends_with(".localhost")
        || host == "local"
        || host.ends_with(".local")
        || host == "internal"
        || host.ends_with(".internal")
        || host == "home.arpa"
        || host.ends_with(".home.arpa")
}

fn authority_contains_at(raw: &str) -> bool {
    let Some((_, rest)) = raw.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    authority.contains('@')
}

/// Synchronous syntactic URL validation.
///
/// Requires scheme `http` or `https`, a host, no embedded credentials (userinfo),
/// no port 0, and (unless `policy.allow_private_network`) rejects IP literals in
/// forbidden ranges and local hostnames (`localhost`, `*.localhost`, `*.local`,
/// `*.internal`, `*.home.arpa`). Hostnames are not resolved here; use
/// [`validate_url_resolved`] before issuing a request.
pub fn validate_url(raw: &str, policy: &UrlPolicy) -> Result<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(LaflixError::Validation("url is empty".into()));
    }
    let url = Url::parse(trimmed)
        .map_err(|err| LaflixError::Validation(format!("invalid url: {err}")))?;
    match url.scheme() {
        "http" | "https" => {}
        other => {
            return Err(LaflixError::BlockedUrl(format!(
                "url scheme '{other}' is not allowed; only http and https are supported"
            )))
        }
    }
    if url.port() == Some(0) {
        return Err(LaflixError::Validation("url port 0 is not allowed".into()));
    }
    if !url.username().is_empty() || url.password().is_some() || authority_contains_at(trimmed) {
        return Err(LaflixError::BlockedUrl(
            "embedded credentials in urls are not allowed".into(),
        ));
    }
    let host = url
        .host()
        .ok_or_else(|| LaflixError::Validation("url has no host".into()))?;
    match host {
        Host::Domain(domain) => {
            if !policy.allow_private_network && is_forbidden_hostname(domain) {
                return Err(LaflixError::BlockedUrl(format!(
                    "host '{domain}' is not allowed on the public network policy"
                )));
            }
        }
        Host::Ipv4(ip) => {
            if !policy.allow_private_network && is_forbidden_ip(IpAddr::V4(ip)) {
                return Err(LaflixError::BlockedUrl(format!(
                    "target address {ip} is not allowed on the public network policy"
                )));
            }
        }
        Host::Ipv6(ip) => {
            if !policy.allow_private_network && is_forbidden_ip(IpAddr::V6(ip)) {
                return Err(LaflixError::BlockedUrl(format!(
                    "target address {ip} is not allowed on the public network policy"
                )));
            }
        }
    }
    Ok(url)
}

/// Full validation: [`validate_url`] plus, when private networks are disallowed,
/// DNS resolution of domain hosts via `tokio::net::lookup_host`. Rejects when any
/// resolved address is in a forbidden range.
pub async fn validate_url_resolved(raw: &str, policy: &UrlPolicy) -> Result<Url> {
    let url = validate_url(raw, policy)?;
    if policy.allow_private_network {
        return Ok(url);
    }
    match url.host() {
        Some(Host::Ipv4(_)) | Some(Host::Ipv6(_)) => Ok(url),
        Some(Host::Domain(domain)) => {
            let port = url.port_or_known_default().unwrap_or(80);
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((domain, port))
                .await
                .map_err(|err| {
                    LaflixError::Network(format!("dns resolution failed for '{domain}': {err}"))
                })?
                .collect();
            if addrs.is_empty() {
                return Err(LaflixError::Network(format!(
                    "dns resolution returned no addresses for '{domain}'"
                )));
            }
            if let Some(blocked) = addrs.iter().find(|addr| is_forbidden_ip(addr.ip())) {
                return Err(LaflixError::BlockedUrl(format!(
                    "host '{domain}' resolves to blocked address {}",
                    blocked.ip()
                )));
            }
            Ok(url)
        }
        None => Err(LaflixError::Validation("url has no host".into())),
    }
}

// ---------------------------------------------------------------------------
// Guarded HTTP client
// ---------------------------------------------------------------------------

/// Decides whether a redirect hop is acceptable. Pure so it can be unit-tested
/// without TLS: the previous list is everything requested so far (including the
/// original URL), `target` is the resolved redirect location.
fn validate_redirect(previous: &[Url], target: &Url, policy: &UrlPolicy) -> std::result::Result<(), String> {
    if previous.len() > MAX_REDIRECTS {
        return Err(format!("too many redirects (limit is {MAX_REDIRECTS})"));
    }
    validate_url(target.as_str(), policy).map_err(|err| err.to_string())?;
    if let Some(last) = previous.last() {
        if last.scheme() == "https" && target.scheme() != "https" {
            return Err("redirect from https to a non-https scheme is not allowed".into());
        }
    }
    Ok(())
}

/// Builds a `reqwest` client with a 5 s connect timeout, overall `timeout`,
/// gzip/deflate decoding, the LAFLIX user agent and a redirect policy that
/// validates each hop with `policy` (scheme, credentials, port 0, private
/// targets, https->http downgrade, at most 5 hops).
pub fn build_http_client(policy: UrlPolicy, timeout: Duration) -> Result<reqwest::Client> {
    let redirect_policy = reqwest::redirect::Policy::custom(move |attempt| {
        match validate_redirect(attempt.previous(), attempt.url(), &policy) {
            Ok(()) => attempt.follow(),
            Err(reason) => {
                tracing::warn!(target: "laflix_security::http", url = %attempt.url(), %reason, "blocked redirect");
                attempt.error(reason)
            }
        }
    });
    reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(timeout)
        .redirect(redirect_policy)
        .gzip(true)
        .deflate(true)
        .user_agent(USER_AGENT)
        .build()
        .map_err(|err| LaflixError::Other(format!("failed to build http client: {err}")))
}

fn map_transport_error(err: reqwest::Error, context: &str) -> LaflixError {
    if err.is_timeout() {
        LaflixError::Timeout(format!("{context}: {err}"))
    } else if err.is_redirect() {
        LaflixError::BlockedUrl(format!("{context}: {err}"))
    } else {
        LaflixError::Network(format!("{context}: {err}"))
    }
}

fn response_too_large(max_bytes: usize) -> LaflixError {
    LaflixError::Validation(format!("response too large (limit is {max_bytes} bytes)"))
}

/// Validates `url` (including DNS when the policy blocks private networks), performs
/// a GET request, requires a 2xx status, rejects a declared `Content-Length` above
/// `max_bytes`, and streams the body while aborting if more than `max_bytes` arrive.
/// Returns the body and the optional `Content-Type` header.
pub async fn fetch_limited_bytes(
    client: &reqwest::Client,
    url: &Url,
    policy: &UrlPolicy,
    max_bytes: usize,
) -> Result<(Vec<u8>, Option<String>)> {
    validate_url_resolved(url.as_str(), policy).await?;

    let response = client
        .get(url.clone())
        .send()
        .await
        .map_err(|err| map_transport_error(err, "request failed"))?;

    let status = response.status();
    if !status.is_success() {
        return Err(LaflixError::Upstream(format!(
            "request to {} returned HTTP {}",
            url.host_str().unwrap_or("?"),
            status.as_u16()
        )));
    }

    let content_length = response.content_length();
    if let Some(len) = content_length {
        if len > max_bytes as u64 {
            return Err(response_too_large(max_bytes));
        }
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);

    // Never reserve capacity based on an untrusted length beyond the cap (and a small
    // initial window), so a spoofed header cannot force a huge allocation.
    let initial_capacity = content_length
        .unwrap_or(0)
        .min(max_bytes as u64)
        .min(64 * 1024) as usize;
    let mut body = Vec::with_capacity(initial_capacity);
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|err| map_transport_error(err, "failed while reading response body"))?;
        if chunk.len() > max_bytes.saturating_sub(body.len()) {
            return Err(response_too_large(max_bytes));
        }
        body.extend_from_slice(&chunk);
    }

    Ok((body, content_type))
}

// ---------------------------------------------------------------------------
// Path confinement and filename sanitizing
// ---------------------------------------------------------------------------

/// Confines a user-supplied relative path within `root`.
///
/// Rejects empty paths, absolute paths (including Windows prefixes) and any `..`
/// component. `root` is canonicalized, then the candidate is resolved: if it exists
/// (including through symlinks) its canonical path must stay under the canonical
/// root; if it does not exist yet, the nearest existing ancestor is canonicalized
/// and checked before the remaining normal components are appended.
pub fn ensure_within_root(root: &Path, candidate: &Path) -> Result<PathBuf> {
    if candidate.as_os_str().is_empty() {
        return Err(LaflixError::Validation("path is empty".into()));
    }
    if candidate.is_absolute() {
        return Err(LaflixError::Validation(format!(
            "absolute paths are not allowed: {}",
            candidate.display()
        )));
    }
    for component in candidate.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir => {
                return Err(LaflixError::Validation(format!(
                    "path traversal ('..') is not allowed: {}",
                    candidate.display()
                )))
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(LaflixError::Validation(format!(
                    "absolute paths are not allowed: {}",
                    candidate.display()
                )))
            }
        }
    }

    let root_canon = fs::canonicalize(root).map_err(|err| {
        LaflixError::Io(format!("failed to resolve root {}: {err}", root.display()))
    })?;
    if !root_canon.is_dir() {
        return Err(LaflixError::Validation(format!(
            "root is not a directory: {}",
            root.display()
        )));
    }

    let mut probe = root_canon.join(candidate);
    let mut tail: Vec<OsString> = Vec::new();
    loop {
        match fs::canonicalize(&probe) {
            Ok(canon) => {
                if !canon.starts_with(&root_canon) {
                    return Err(LaflixError::PermissionDenied(format!(
                        "path escapes root: {}",
                        candidate.display()
                    )));
                }
                if !tail.is_empty() && !canon.is_dir() {
                    return Err(LaflixError::Io(format!(
                        "cannot resolve path beneath non-directory: {}",
                        candidate.display()
                    )));
                }
                let mut resolved = canon;
                for part in tail.iter().rev() {
                    resolved.push(part);
                }
                if !resolved.starts_with(&root_canon) {
                    return Err(LaflixError::PermissionDenied(format!(
                        "path escapes root: {}",
                        candidate.display()
                    )));
                }
                return Ok(resolved);
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                // A dangling symlink also canonicalizes to NotFound; it must not be
                // mistaken for an ordinary missing path.
                if let Ok(metadata) = fs::symlink_metadata(&probe) {
                    if metadata.file_type().is_symlink() {
                        return Err(LaflixError::PermissionDenied(format!(
                            "path traverses a dangling symlink: {}",
                            candidate.display()
                        )));
                    }
                }
                match probe.file_name() {
                    Some(name) => {
                        tail.push(name.to_os_string());
                        if !probe.pop() {
                            return Err(LaflixError::Io(format!(
                                "failed to resolve path {}",
                                candidate.display()
                            )));
                        }
                    }
                    None => {
                        return Err(LaflixError::Io(format!(
                            "failed to resolve path {}",
                            candidate.display()
                        )))
                    }
                }
            }
            Err(err) => {
                return Err(LaflixError::Io(format!(
                    "failed to resolve path {}: {err}",
                    candidate.display()
                )))
            }
        }
    }
}

/// Produces a safe single filename component: removes path separators, control
/// characters and Windows-forbidden characters (`< > : " | ? *`), trims trailing
/// spaces/dots, neutralizes Windows reserved device names (`CON`, `PRN`, `AUX`,
/// `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`) by prefixing `_`, caps the result at 120
/// characters and falls back to `"file"` when nothing usable remains.
pub fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*')
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches([' ', '.']).to_string();
    if is_unusable_name(&cleaned) {
        return "file".to_string();
    }
    let mut prefixed = cleaned;
    if is_reserved_windows_name(&prefixed) {
        prefixed.insert(0, '_');
    }
    let limited: String = prefixed.chars().take(MAX_FILENAME_CHARS).collect();
    let limited = limited.trim_end_matches([' ', '.']).to_string();
    if is_unusable_name(&limited) {
        return "file".to_string();
    }
    limited
}

fn is_unusable_name(name: &str) -> bool {
    name.is_empty() || name == "." || name == ".."
}

fn is_reserved_windows_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    match stem.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" => true,
        _ => {
            let bytes = stem.as_bytes();
            bytes.len() == 4
                && (&stem[..3] == "COM" || &stem[..3] == "LPT")
                && (b'1'..=b'9').contains(&bytes[3])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    // ----- helpers ---------------------------------------------------------

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("laflix-security-{label}-{}", generate_token()));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn request_path(head: &str) -> &str {
        head.lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .unwrap_or("/")
    }

    fn request_header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
        head.lines().skip(1).find_map(|line| {
            let (key, value) = line.split_once(':')?;
            if key.trim().eq_ignore_ascii_case(name) {
                Some(value.trim())
            } else {
                None
            }
        })
    }

    fn response(status: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
        let mut out = format!("HTTP/1.1 {status}\r\n");
        for (key, value) in headers {
            out.push_str(&format!("{key}: {value}\r\n"));
        }
        out.push_str(&format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        ));
        let mut bytes = out.into_bytes();
        bytes.extend_from_slice(body);
        bytes
    }

    fn chunked_response(content_type: &str, chunks: &[&[u8]]) -> Vec<u8> {
        let mut out = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
        )
        .into_bytes();
        for chunk in chunks {
            out.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
            out.extend_from_slice(chunk);
            out.extend_from_slice(b"\r\n");
        }
        out.extend_from_slice(b"0\r\n\r\n");
        out
    }

    /// Minimal HTTP/1.1 test server bound to 127.0.0.1. The handler receives the full
    /// request head (request line + headers) and returns the raw response bytes.
    async fn spawn_http_server<F>(handler: F) -> (SocketAddr, tokio::task::JoinHandle<()>)
    where
        F: Fn(&str) -> Vec<u8> + Send + Sync + 'static,
    {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("bind test listener");
        let addr = listener.local_addr().expect("listener local addr");
        let handler = Arc::new(handler);
        let handle = tokio::spawn(async move {
            loop {
                let (mut stream, _) = match listener.accept().await {
                    Ok(pair) => pair,
                    Err(_) => break,
                };
                let handler = Arc::clone(&handler);
                tokio::spawn(async move {
                    let mut buf = Vec::with_capacity(1024);
                    let mut tmp = [0u8; 1024];
                    loop {
                        match stream.read(&mut tmp).await {
                            Ok(0) => return,
                            Ok(n) => {
                                buf.extend_from_slice(&tmp[..n]);
                                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 32 * 1024 {
                                    break;
                                }
                            }
                            Err(_) => return,
                        }
                    }
                    let head = String::from_utf8_lossy(&buf).into_owned();
                    let reply = handler(&head);
                    let _ = stream.write_all(&reply).await;
                    let _ = stream.shutdown().await;
                });
            }
        });
        (addr, handle)
    }

    fn local_url(addr: SocketAddr, path: &str) -> Url {
        Url::parse(&format!("http://127.0.0.1:{}{path}", addr.port())).expect("local url")
    }

    // ----- tokens ----------------------------------------------------------

    #[test]
    fn generate_token_is_64_hex_chars_and_unique() {
        let first = generate_token();
        assert_eq!(first.len(), 64);
        assert!(first.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert_eq!(hex::decode(&first).expect("valid hex").len(), 32);

        let mut seen = std::collections::HashSet::new();
        for _ in 0..32 {
            let token = generate_token();
            assert_eq!(token.len(), 64);
            assert!(seen.insert(token), "duplicate token generated");
        }
    }

    #[test]
    fn constant_time_eq_matches_semantics() {
        assert!(constant_time_eq("", ""));
        assert!(constant_time_eq("secret-token", "secret-token"));
        assert!(!constant_time_eq("secret-token", "secret-tokeN"));
        assert!(!constant_time_eq("secret-token", "secret-token "));
        assert!(!constant_time_eq("short", "longer"));
        assert!(!constant_time_eq("a", ""));
    }

    // ----- sealing ---------------------------------------------------------

    #[test]
    fn seal_and_open_roundtrip() {
        let key = random_bytes::<32>().expect("key");
        for (plaintext, aad) in [
            (&b"hello laflix"[..], &b"settings"[..]),
            (&b""[..], &b""[..]),
            (&[0u8; 64][..], &b"binary\0aad"[..]),
        ] {
            let token = seal_secret(&key, plaintext, aad).expect("seal");
            let opened = open_secret(&key, &token, aad).expect("open");
            assert_eq!(opened, plaintext);
        }
    }

    #[test]
    fn seal_uses_fresh_nonces() {
        let key = random_bytes::<32>().expect("key");
        let a = seal_secret(&key, b"same plaintext", b"aad").expect("seal a");
        let b = seal_secret(&key, b"same plaintext", b"aad").expect("seal b");
        assert_ne!(a, b, "identical ciphertexts would mean nonce reuse");
    }

    #[test]
    fn open_rejects_wrong_key_aad_and_tampering() {
        let key = random_bytes::<32>().expect("key");
        let other_key = random_bytes::<32>().expect("other key");
        let token = seal_secret(&key, b"top secret value", b"aad-1").expect("seal");

        assert!(matches!(
            open_secret(&other_key, &token, b"aad-1"),
            Err(LaflixError::Validation(_))
        ));
        assert!(matches!(
            open_secret(&key, &token, b"aad-2"),
            Err(LaflixError::Validation(_))
        ));
        assert!(matches!(
            open_secret(&key, &token, b""),
            Err(LaflixError::Validation(_))
        ));

        // Flip one bit in the ciphertext/tag portion.
        let mut raw = BASE64_STANDARD.decode(&token).expect("decode");
        let last = raw.len() - 1;
        raw[last] ^= 0x01;
        let tampered = BASE64_STANDARD.encode(&raw);
        assert!(matches!(
            open_secret(&key, &tampered, b"aad-1"),
            Err(LaflixError::Validation(_))
        ));

        // Flip one bit in the nonce.
        let mut raw = BASE64_STANDARD.decode(&token).expect("decode");
        raw[0] ^= 0x80;
        let tampered = BASE64_STANDARD.encode(&raw);
        assert!(matches!(
            open_secret(&key, &tampered, b"aad-1"),
            Err(LaflixError::Validation(_))
        ));
    }

    #[test]
    fn open_rejects_malformed_tokens() {
        let key = random_bytes::<32>().expect("key");
        for bad in ["not base64!!", "", "AAAA", &BASE64_STANDARD.encode([0u8; 20])] {
            assert!(
                matches!(open_secret(&key, bad, b""), Err(LaflixError::Validation(_))),
                "token {bad:?} should be rejected"
            );
        }
    }

    // ----- key file --------------------------------------------------------

    #[test]
    fn load_or_create_key_persists_key_with_restrictive_permissions() {
        let dir = TempDir::new("key");
        let key_path = dir.path.join("nested").join("sealing.key");

        let first = load_or_create_key(&key_path).expect("create key");
        let raw = fs::read(&key_path).expect("key file exists");
        assert_eq!(raw.len(), 32);
        assert_eq!(raw.as_slice(), &first);

        let second = load_or_create_key(&key_path).expect("reload key");
        assert_eq!(first, second);
        assert_eq!(fs::read(&key_path).expect("key file").as_slice(), &first);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&key_path).expect("metadata").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "key file must be owner-only on unix");
        }
    }

    #[test]
    fn load_or_create_key_rejects_wrong_length_file() {
        let dir = TempDir::new("badkey");
        let key_path = dir.path.join("short.key");
        fs::write(&key_path, [7u8; 16]).expect("write short key");
        let err = load_or_create_key(&key_path).expect_err("short key must fail");
        assert!(matches!(err, LaflixError::Validation(_)), "unexpected: {err:?}");
        // The bad file must not be overwritten.
        assert_eq!(fs::read(&key_path).expect("key still exists").len(), 16);
    }

    // ----- URL validation --------------------------------------------------

    #[test]
    fn validate_url_accepts_public_http_urls() {
        let policy = UrlPolicy::default();
        for raw in [
            "https://example.com",
            "https://example.com/path?q=1#frag",
            "http://example.com:8080/a/b",
            "https://8.8.8.8/dns",
            "https://[2606:4700:4700::1111]/",
        ] {
            let url = validate_url(raw, &policy).unwrap_or_else(|err| panic!("{raw}: {err}"));
            assert!(url.scheme() == "http" || url.scheme() == "https");
        }
        // Leading/trailing whitespace around a valid URL is tolerated.
        let url = validate_url("  https://example.com/x  ", &policy).expect("trimmed url");
        assert_eq!(url.as_str(), "https://example.com/x");
    }

    #[test]
    fn validate_url_rejects_disallowed_schemes() {
        let policy = UrlPolicy::default();
        for raw in [
            "ftp://example.com/file",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "data:text/plain,hello",
            "ws://example.com/socket",
            "gopher://example.com/",
        ] {
            let err = validate_url(raw, &policy).expect_err(raw);
            assert!(
                matches!(err, LaflixError::BlockedUrl(_) | LaflixError::Validation(_)),
                "{raw}: unexpected {err:?}"
            );
        }
    }

    #[test]
    fn validate_url_rejects_credentials_and_port_zero() {
        let policy = UrlPolicy::default();
        for raw in [
            "https://user:pass@example.com/",
            "https://user@example.com/",
            "https://:pass@example.com/",
            "https://@example.com/",
        ] {
            let err = validate_url(raw, &policy).expect_err(raw);
            assert!(matches!(err, LaflixError::BlockedUrl(_)), "{raw}: unexpected {err:?}");
        }
        // '@' in path/query is not userinfo.
        assert!(validate_url("https://example.com/@user", &policy).is_ok());
        assert!(validate_url("https://example.com/?email=a@b.com", &policy).is_ok());

        for raw in ["http://example.com:0/", "https://example.com:0/path"] {
            let err = validate_url(raw, &policy).expect_err(raw);
            assert!(matches!(err, LaflixError::Validation(_)), "{raw}: unexpected {err:?}");
        }
    }

    #[test]
    fn validate_url_rejects_malformed_input() {
        let policy = UrlPolicy::default();
        for raw in ["", "   ", "not a url", "http://", "https://exa mple.com/", "http://example.com:99999/"] {
            assert!(validate_url(raw, &policy).is_err(), "{raw:?} should be rejected");
        }
    }

    #[test]
    fn validate_url_blocks_private_targets_by_default() {
        let policy = UrlPolicy::default();
        for raw in [
            "http://127.0.0.1/",
            "http://127.0.0.1:8080/admin",
            "http://10.0.0.1/",
            "http://172.16.5.4/",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://100.64.0.1/",
            "http://0.0.0.0/",
            "http://224.0.0.1/",
            "http://255.255.255.255/",
            "http://[::1]/",
            "http://[::]/",
            "http://[fc00::1]/",
            "http://[fd12:3456::1]/",
            "http://[fe80::1]/",
            "http://[ff02::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://localhost/",
            "http://LOCALHOST:3000/",
            "http://localhost./",
            "http://api.localhost/",
            "http://printer.local/",
            "http://service.internal/",
            "http://nas.home.arpa/",
            "http://2130706433/",
            "http://0x7f000001/",
        ] {
            let err = validate_url(raw, &policy).expect_err(raw);
            assert!(matches!(err, LaflixError::BlockedUrl(_)), "{raw}: unexpected {err:?}");
        }
    }

    #[test]
    fn validate_url_allows_private_targets_when_policy_permits() {
        let policy = UrlPolicy { allow_private_network: true };
        for raw in [
            "http://127.0.0.1:8080/",
            "http://10.0.0.5/",
            "http://localhost:11434/api",
            "http://nas.home.arpa/",
            "http://[::1]:9000/",
        ] {
            assert!(validate_url(raw, &policy).is_ok(), "{raw} should be allowed");
        }
        // Even with private networks allowed, scheme/credentials/port rules still apply.
        assert!(validate_url("ftp://127.0.0.1/", &policy).is_err());
        assert!(validate_url("http://user:pass@127.0.0.1/", &policy).is_err());
        assert!(validate_url("http://127.0.0.1:0/", &policy).is_err());
    }

    #[test]
    fn is_forbidden_ip_covers_specified_ranges() {
        let forbidden = [
            "0.0.0.0",
            "0.1.2.3",
            "10.0.0.1",
            "10.255.255.255",
            "100.64.0.1",
            "100.127.255.254",
            "127.0.0.1",
            "127.255.255.254",
            "169.254.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.0.1",
            "192.168.255.255",
            "224.0.0.1",
            "239.255.255.255",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "fc00::1",
            "fd12:3456:789a::1",
            "fe80::1",
            "febf::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:192.168.1.1",
            "::ffff:0:0",
            "::127.0.0.1",
        ];
        for raw in forbidden {
            let ip: IpAddr = raw.parse().expect("test ip");
            assert!(is_forbidden_ip(ip), "{raw} should be forbidden");
        }

        let allowed = [
            "1.1.1.1",
            "8.8.8.8",
            "9.255.255.255",
            "11.0.0.1",
            "93.184.216.34",
            "100.63.255.255",
            "100.128.0.0",
            "172.15.255.255",
            "172.32.0.1",
            "192.167.255.255",
            "192.169.0.1",
            "223.255.255.255",
            "2606:4700:4700::1111",
            "2001:4860:4860::8888",
            "::ffff:8.8.8.8",
            "fe00::1",
        ];
        for raw in allowed {
            let ip: IpAddr = raw.parse().expect("test ip");
            assert!(!is_forbidden_ip(ip), "{raw} should be allowed");
        }
    }

    #[tokio::test]
    async fn validate_url_resolved_handles_policies_and_literals() {
        let permissive = UrlPolicy { allow_private_network: true };
        // Permissive policy never resolves DNS, so arbitrary names succeed offline.
        assert!(validate_url_resolved("https://does-not-resolve.invalid/x", &permissive).await.is_ok());
        assert!(validate_url_resolved("http://localhost:5000/", &permissive).await.is_ok());
        assert!(validate_url_resolved("http://127.0.0.1:5000/", &permissive).await.is_ok());

        let strict = UrlPolicy::default();
        // Public IP literals skip DNS and pass.
        assert!(validate_url_resolved("https://8.8.8.8/x", &strict).await.is_ok());
        assert!(validate_url_resolved("https://[2606:4700:4700::1111]/x", &strict).await.is_ok());
        // Private literals and local hostnames are rejected before any DNS lookup.
        for raw in [
            "http://127.0.0.1:5000/",
            "http://10.1.2.3/",
            "http://[::1]/",
            "http://[::ffff:192.168.0.1]/",
            "http://localhost:5000/",
            "http://foo.localhost/",
            "http://router.local/",
            "http://db.internal/",
            "http://box.home.arpa/",
        ] {
            let err = validate_url_resolved(raw, &strict).await.expect_err(raw);
            assert!(matches!(err, LaflixError::BlockedUrl(_)), "{raw}: unexpected {err:?}");
        }
        // Syntax errors surface the same way as validate_url.
        assert!(validate_url_resolved("ftp://example.com/", &strict).await.is_err());
    }

    // ----- redirect policy -------------------------------------------------

    #[test]
    fn redirect_validation_rules() {
        let strict = UrlPolicy::default();
        let permissive = UrlPolicy { allow_private_network: true };
        let prev_https = Url::parse("https://example.com/a").expect("url");
        let prev_http = Url::parse("http://example.com/a").expect("url");
        let target_http = Url::parse("http://example.com/b").expect("url");
        let target_https = Url::parse("https://cdn.example.com/b").expect("url");

        // https -> http downgrade is always rejected, even if private networks are allowed.
        assert!(validate_redirect(std::slice::from_ref(&prev_https), &target_http, &strict).is_err());
        assert!(validate_redirect(std::slice::from_ref(&prev_https), &target_http, &permissive).is_err());

        // https -> https and http -> https are fine.
        assert!(validate_redirect(std::slice::from_ref(&prev_https), &target_https, &strict).is_ok());
        assert!(validate_redirect(std::slice::from_ref(&prev_http), &target_https, &strict).is_ok());

        // Private targets are rejected under the strict policy only.
        let private_target = Url::parse("http://192.168.1.10/x").expect("url");
        assert!(validate_redirect(std::slice::from_ref(&prev_http), &private_target, &strict).is_err());
        assert!(validate_redirect(std::slice::from_ref(&prev_http), &private_target, &permissive).is_ok());

        for bad in [
            "http://localhost/x",
            "http://foo.internal/x",
            "http://u:p@example.com/",
            "ftp://example.com/",
            "file:///etc/passwd",
            "http://example.com:0/",
        ] {
            let target = Url::parse(bad).expect("url");
            assert!(
                validate_redirect(std::slice::from_ref(&prev_http), &target, &strict).is_err(),
                "{bad} should be rejected as a redirect target"
            );
        }

        // At most 5 redirect hops: `previous` holds the URLs requested so far.
        let five = vec![prev_http.clone(); MAX_REDIRECTS];
        let six = vec![prev_http.clone(); MAX_REDIRECTS + 1];
        assert!(validate_redirect(&five, &target_https, &permissive).is_ok());
        assert!(validate_redirect(&six, &target_https, &permissive).is_err());
    }

    // ----- HTTP client -----------------------------------------------------

    #[tokio::test]
    async fn client_sends_laflix_user_agent_and_fetches_body() {
        let captured = Arc::new(Mutex::new(None::<Option<String>>));
        let captured_handler = Arc::clone(&captured);
        let (addr, handle) = spawn_http_server(move |head| {
            if let Ok(mut slot) = captured_handler.lock() {
                *slot = Some(request_header(head, "user-agent").map(str::to_owned));
            }
            match request_path(head) {
                "/ok" => response(
                    "200 OK",
                    &[("Content-Type", "text/plain; charset=utf-8")],
                    b"hello laflix",
                ),
                _ => response("404 Not Found", &[("Content-Type", "text/plain")], b"nope"),
            }
        })
        .await;

        let policy = UrlPolicy { allow_private_network: true };
        let client = build_http_client(policy, Duration::from_secs(5)).expect("client");

        let (body, content_type) = fetch_limited_bytes(&client, &local_url(addr, "/ok"), &policy, 1024)
            .await
            .expect("fetch /ok");
        assert_eq!(body, b"hello laflix");
        assert_eq!(content_type.as_deref(), Some("text/plain; charset=utf-8"));

        let ua = captured
            .lock()
            .expect("lock")
            .clone()
            .expect("handler captured user agent");
        assert_eq!(ua.as_deref(), Some(USER_AGENT));

        let err = fetch_limited_bytes(&client, &local_url(addr, "/missing"), &policy, 1024)
            .await
            .expect_err("404 must fail");
        assert!(matches!(err, LaflixError::Upstream(_)), "unexpected: {err:?}");

        handle.abort();
    }

    #[tokio::test]
    async fn fetch_limited_bytes_enforces_cap_from_content_length() {
        let (addr, handle) = spawn_http_server(move |_head| {
            let body = vec![b'x'; 4096];
            response("200 OK", &[("Content-Type", "application/octet-stream")], &body)
        })
        .await;
        let policy = UrlPolicy { allow_private_network: true };
        let client = build_http_client(policy, Duration::from_secs(5)).expect("client");

        let err = fetch_limited_bytes(&client, &local_url(addr, "/big"), &policy, 100)
            .await
            .expect_err("content-length above cap must fail");
        match err {
            LaflixError::Validation(message) => assert!(message.contains("response too large"), "{message}"),
            other => panic!("unexpected error: {other:?}"),
        }
        // At the exact cap it succeeds.
        let (body, _) = fetch_limited_bytes(&client, &local_url(addr, "/big"), &policy, 4096)
            .await
            .expect("exact cap is allowed");
        assert_eq!(body.len(), 4096);
        handle.abort();
    }

    #[tokio::test]
    async fn fetch_limited_bytes_enforces_cap_while_streaming() {
        let chunk_a = [b'a'; 64];
        let chunk_b = [b'b'; 64];
        let chunk_c = [b'c'; 64];
        let eof_body = [b'e'; 512];
        let (addr, handle) = spawn_http_server(move |head| match request_path(head) {
            "/chunked-ok" => chunked_response("text/plain", &[&chunk_a, &chunk_b]),
            "/chunked-big" => chunked_response("application/octet-stream", &[&chunk_a, &chunk_b, &chunk_c]),
            "/eof-big" => {
                // No Content-Length, no chunked framing: body delimited by connection close.
                let mut out = b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n".to_vec();
                out.extend_from_slice(&eof_body);
                out
            }
            _ => response("404 Not Found", &[], b""),
        })
        .await;
        let policy = UrlPolicy { allow_private_network: true };
        let client = build_http_client(policy, Duration::from_secs(5)).expect("client");

        let (body, content_type) = fetch_limited_bytes(&client, &local_url(addr, "/chunked-ok"), &policy, 200)
            .await
            .expect("chunked body under cap");
        assert_eq!(body.len(), 128);
        assert_eq!(&body[..64], &chunk_a[..]);
        assert_eq!(&body[64..], &chunk_b[..]);
        assert_eq!(content_type.as_deref(), Some("text/plain"));

        for (path, cap) in [("/chunked-big", 100usize), ("/chunked-big", 191), ("/eof-big", 256)] {
            let err = fetch_limited_bytes(&client, &local_url(addr, path), &policy, cap)
                .await
                .expect_err("oversized stream must fail");
            match err {
                LaflixError::Validation(message) => assert!(message.contains("response too large"), "{message}"),
                other => panic!("{path}: unexpected error: {other:?}"),
            }
        }
        // Streaming body exactly at the cap succeeds.
        let (body, _) = fetch_limited_bytes(&client, &local_url(addr, "/chunked-big"), &policy, 192)
            .await
            .expect("exact streamed cap");
        assert_eq!(body.len(), 192);
        let (body, _) = fetch_limited_bytes(&client, &local_url(addr, "/eof-big"), &policy, 512)
            .await
            .expect("eof-delimited body at cap");
        assert_eq!(body.len(), 512);
        handle.abort();
    }

    #[tokio::test]
    async fn fetch_limited_bytes_blocks_private_target_before_any_request() {
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_handler = Arc::clone(&hits);
        let (addr, handle) = spawn_http_server(move |_head| {
            hits_handler.fetch_add(1, Ordering::SeqCst);
            response("200 OK", &[], b"should not be reached")
        })
        .await;

        let policy = UrlPolicy::default();
        let client = build_http_client(policy, Duration::from_secs(2)).expect("client");
        // localhost / 127.0.0.1 are loopback and blocked under the default policy.
        for url in [local_url(addr, "/ok")] {
            let err = fetch_limited_bytes(&client, &url, &policy, 1024)
                .await
                .expect_err("private target must be blocked");
            assert!(matches!(err, LaflixError::BlockedUrl(_)), "unexpected: {err:?}");
        }
        assert_eq!(hits.load(Ordering::SeqCst), 0, "blocked URL must never reach the server");
        handle.abort();
    }

    #[tokio::test]
    async fn client_rejects_redirects_to_private_or_unsafe_targets() {
        let (addr, handle) = spawn_http_server(|head| match request_path(head) {
            "/to-private" => response("302 Found", &[("Location", "http://10.0.0.1/secret")], b""),
            "/to-localhost" => response("302 Found", &[("Location", "http://localhost/admin")], b""),
            "/to-metadata" => response("302 Found", &[("Location", "http://169.254.169.254/latest/meta-data/")], b""),
            "/to-creds" => response("302 Found", &[("Location", "http://user:pass@example.com/")], b""),
            "/to-ftp" => response("302 Found", &[("Location", "ftp://example.com/file")], b""),
            _ => response("200 OK", &[], b"ok"),
        })
        .await;

        // The initial URL is passed straight to reqwest here to exercise the client's
        // redirect guard in isolation; fetch_limited_bytes would screen the first URL.
        let policy = UrlPolicy::default();
        let client = build_http_client(policy, Duration::from_secs(5)).expect("client");
        for path in ["/to-private", "/to-localhost", "/to-metadata", "/to-creds", "/to-ftp"] {
            let url = local_url(addr, path);
            let err = client
                .get(url)
                .send()
                .await
                .expect_err("redirect target should be rejected");
            assert!(err.is_redirect(), "{path}: expected a redirect policy error, got: {err}");
        }
        handle.abort();
    }

    #[tokio::test]
    async fn client_follows_redirect_chain_and_enforces_hop_limit() {
        let (addr, handle) = spawn_http_server(|head| {
            let path = request_path(head);
            if path == "/r1" {
                response("302 Found", &[("Location", "/r2")], b"")
            } else if path == "/r2" {
                response("301 Moved Permanently", &[("Location", "/final")], b"")
            } else if path == "/final" {
                response("200 OK", &[("Content-Type", "text/plain")], b"done")
            } else if let Some(rest) = path.strip_prefix("/hop/") {
                let hop = rest.parse::<usize>().unwrap_or(usize::MAX);
                if hop < 6 {
                    let location = format!("/hop/{}", hop + 1);
                    response("302 Found", &[("Location", location.as_str())], b"")
                } else {
                    response("200 OK", &[("Content-Type", "text/plain")], b"end")
                }
            } else {
                response("404 Not Found", &[], b"")
            }
        })
        .await;

        let policy = UrlPolicy { allow_private_network: true };
        let client = build_http_client(policy, Duration::from_secs(5)).expect("client");

        let (body, _) = fetch_limited_bytes(&client, &local_url(addr, "/r1"), &policy, 64)
            .await
            .expect("two-hop redirect chain");
        assert_eq!(body, b"done");

        // Five redirects (reaching /hop/6 from /hop/1) are allowed.
        let (body, _) = fetch_limited_bytes(&client, &local_url(addr, "/hop/1"), &policy, 64)
            .await
            .expect("five redirects allowed");
        assert_eq!(body, b"end");

        // A sixth redirect is rejected by the policy.
        let err = fetch_limited_bytes(&client, &local_url(addr, "/hop/0"), &policy, 64)
            .await
            .expect_err("six redirects must be rejected");
        assert!(matches!(err, LaflixError::BlockedUrl(_)), "unexpected: {err:?}");

        // Errors from the policy surface as BlockedUrl on a direct client send too.
        let raw_err = client
            .get(local_url(addr, "/hop/0"))
            .send()
            .await
            .expect_err("hop limit error");
        assert!(raw_err.is_redirect(), "expected redirect error, got: {raw_err}");
        handle.abort();
    }

    #[tokio::test]
    async fn fetch_limited_bytes_times_out_on_slow_server() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let server = tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf).await;
                tokio::time::sleep(Duration::from_millis(700)).await;
                let _ = stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                    .await;
            }
        });

        let policy = UrlPolicy { allow_private_network: true };
        let client = build_http_client(policy, Duration::from_millis(120)).expect("client");
        let err = fetch_limited_bytes(&client, &local_url(addr, "/slow"), &policy, 64)
            .await
            .expect_err("slow server must time out");
        assert!(matches!(err, LaflixError::Timeout(_)), "unexpected: {err:?}");
        server.abort();
    }

    // ----- path confinement ------------------------------------------------

    #[test]
    fn ensure_within_root_accepts_existing_and_missing_relative_paths() {
        let dir = TempDir::new("confine-ok");
        let root = &dir.path;
        let root_canon = fs::canonicalize(root).expect("canonical root");
        fs::create_dir_all(root.join("sub")).expect("create sub");
        fs::write(root.join("sub").join("file.txt"), b"data").expect("write file");

        let existing = ensure_within_root(root, Path::new("sub/file.txt")).expect("existing file");
        assert_eq!(existing, root_canon.join("sub").join("file.txt"));
        assert!(existing.starts_with(&root_canon));

        let missing = ensure_within_root(root, Path::new("sub/new.txt")).expect("missing file in existing dir");
        assert_eq!(missing, root_canon.join("sub").join("new.txt"));
        assert!(!missing.exists());

        let deep_missing = ensure_within_root(root, Path::new("fresh/deep/file.txt")).expect("deep missing path");
        assert_eq!(deep_missing, root_canon.join("fresh").join("deep").join("file.txt"));
        assert!(!deep_missing.exists());

        let dotted = ensure_within_root(root, Path::new("./sub/./file.txt")).expect("curdir components");
        assert_eq!(dotted, root_canon.join("sub").join("file.txt"));

        let root_itself = ensure_within_root(root, Path::new(".")).expect("root itself");
        assert_eq!(root_itself, root_canon);
    }

    #[test]
    fn ensure_within_root_rejects_absolute_and_parent_traversal() {
        let dir = TempDir::new("confine-bad");
        let root = &dir.path;
        let inside = root.join("inside.txt");
        fs::write(&inside, b"x").expect("write inside");

        let absolute_cases = [inside.clone(), root.clone()];
        for candidate in &absolute_cases {
            let err = ensure_within_root(root, candidate).expect_err("absolute path must fail");
            assert!(matches!(err, LaflixError::Validation(_)), "{}: {err:?}", candidate.display());
        }

        for candidate in [
            "..",
            "../outside.txt",
            "../../Windows/win.ini",
            "sub/../../outside.txt",
            "sub/../inside.txt",
            "a/b/../../../c",
        ] {
            let err = ensure_within_root(root, Path::new(candidate)).expect_err(candidate);
            assert!(matches!(err, LaflixError::Validation(_)), "{candidate}: {err:?}");
        }

        assert!(ensure_within_root(root, Path::new("")).is_err());
        // Non-existent root is an error, not a silent creation.
        let missing_root = root.join("does-not-exist");
        assert!(ensure_within_root(&missing_root, Path::new("file.txt")).is_err());
    }

    #[cfg(unix)]
    fn symlink_dir(src: &Path, dst: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(src, dst)
    }

    #[cfg(windows)]
    fn symlink_dir(src: &Path, dst: &Path) -> io::Result<()> {
        std::os::windows::fs::symlink_dir(src, dst)
    }

    #[cfg(unix)]
    fn symlink_file(src: &Path, dst: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(src, dst)
    }

    #[cfg(windows)]
    fn symlink_file(src: &Path, dst: &Path) -> io::Result<()> {
        std::os::windows::fs::symlink_file(src, dst)
    }

    #[test]
    fn ensure_within_root_rejects_symlink_escapes() {
        let root_dir = TempDir::new("confine-root");
        let outside_dir = TempDir::new("confine-outside");
        let root = &root_dir.path;
        let outside = &outside_dir.path;
        fs::write(outside.join("secret.txt"), b"top secret").expect("write secret");
        fs::create_dir_all(root.join("real")).expect("create real dir");
        fs::write(root.join("real").join("ok.txt"), b"ok").expect("write ok");

        // Internal symlink that stays inside the root is fine.
        let inner_link = root.join("inner-link");
        if symlink_file(&root.join("real").join("ok.txt"), &inner_link).is_ok() {
            let resolved = ensure_within_root(root, Path::new("inner-link")).expect("inner symlink allowed");
            assert!(resolved.starts_with(fs::canonicalize(root).expect("canonical root")));
        }

        // Directory symlink pointing outside the root.
        let escape_dir_link = root.join("escape-dir");
        if symlink_dir(outside, &escape_dir_link).is_ok() {
            let err = ensure_within_root(root, Path::new("escape-dir/secret.txt"))
                .expect_err("existing file through escaping symlink must fail");
            assert!(matches!(err, LaflixError::PermissionDenied(_)), "unexpected: {err:?}");

            let err = ensure_within_root(root, Path::new("escape-dir/new-file.txt"))
                .expect_err("not-yet-existing file through escaping symlink must fail");
            assert!(matches!(err, LaflixError::PermissionDenied(_)), "unexpected: {err:?}");

            // Dangling symlink pointing outside the root.
            let dangling = root.join("dangling");
            if symlink_dir(&outside.join("missing-target"), &dangling).is_ok() {
                assert!(ensure_within_root(root, Path::new("dangling")).is_err());
                assert!(ensure_within_root(root, Path::new("dangling/child.txt")).is_err());
            }
        }

        // File symlink pointing outside the root.
        let escape_file_link = root.join("escape-file");
        if symlink_file(&outside.join("secret.txt"), &escape_file_link).is_ok() {
            let err = ensure_within_root(root, Path::new("escape-file"))
                .expect_err("file symlink escaping root must fail");
            assert!(matches!(err, LaflixError::PermissionDenied(_)), "unexpected: {err:?}");
        }
    }

    // ----- filename sanitizing ---------------------------------------------

    #[test]
    fn sanitize_filename_keeps_ordinary_names() {
        assert_eq!(sanitize_filename("movie.2024.1080p.srt"), "movie.2024.1080p.srt");
        assert_eq!(sanitize_filename("The Matrix (1999) [BluRay].vtt"), "The Matrix (1999) [BluRay].vtt");
        assert_eq!(sanitize_filename("sub-file_01.ass"), "sub-file_01.ass");
        assert_eq!(sanitize_filename("café_字幕.srt"), "café_字幕.srt");
    }

    #[test]
    fn sanitize_filename_strips_separators_controls_and_forbidden_chars() {
        let cleaned = sanitize_filename("../../etc/passwd");
        assert!(!cleaned.contains('/') && !cleaned.contains('\\'));
        assert_eq!(sanitize_filename("a/b\\c"), "abc");
        assert_eq!(sanitize_filename("a\0b\nc\rd\x1fe\x7ff"), "abcdef");
        assert_eq!(sanitize_filename("a:b*c?d\"e<f>g|h"), "abcdefgh");
        assert_eq!(sanitize_filename(".."), "file");
        assert_eq!(sanitize_filename("."), "file");
        assert_eq!(sanitize_filename("////"), "file");
    }

    #[test]
    fn sanitize_filename_neutralizes_reserved_device_names() {
        for (input, expected) in [
            ("CON", "_CON"),
            ("con", "_con"),
            ("CON.txt", "_CON.txt"),
            ("Prn", "_Prn"),
            ("AUX.tar.gz", "_AUX.tar.gz"),
            ("nul", "_nul"),
            ("COM1", "_COM1"),
            ("com9.log", "_com9.log"),
            ("LPT1", "_LPT1"),
            ("lpt9.txt", "_lpt9.txt"),
            ("CON...", "_CON"),
            ("CON .txt", "_CON .txt"),
        ] {
            assert_eq!(sanitize_filename(input), expected, "input {input:?}");
        }
        // Names that merely start with a reserved token are left alone.
        for input in ["CONSOLE", "COM10", "LPT0", "COM0.txt", "auxiliary.txt", "null"] {
            assert_eq!(sanitize_filename(input), input, "input {input:?}");
        }
    }

    #[test]
    fn sanitize_filename_trims_and_limits_length() {
        assert_eq!(sanitize_filename("  report...  "), "report");
        assert_eq!(sanitize_filename("file . . "), "file");
        assert_eq!(sanitize_filename("trailing. . ."), "trailing");

        let long_ascii = "a".repeat(500);
        assert_eq!(sanitize_filename(&long_ascii).chars().count(), 120);

        let long_unicode = "é".repeat(200);
        let limited = sanitize_filename(&long_unicode);
        assert_eq!(limited.chars().count(), 120);
        assert!(!limited.ends_with('.') && !limited.ends_with(' '));

        // Truncation that lands on trailing dots trims them afterwards.
        let ending_dots = format!("{}..tail", "b".repeat(119));
        let limited = sanitize_filename(&ending_dots);
        assert_eq!(limited, "b".repeat(119));

        let with_spaces = format!("{}           tail", "c".repeat(115));
        let limited = sanitize_filename(&with_spaces);
        assert_eq!(limited, "c".repeat(115));
        assert!(!limited.ends_with(' '));
    }

    #[test]
    fn sanitize_filename_never_returns_empty() {
        for input in ["", "   ", "...", " . . ", "\0\n\t", "///\\", "*?<>|:\""] {
            assert_eq!(sanitize_filename(input), "file", "input {input:?}");
        }
    }
}
