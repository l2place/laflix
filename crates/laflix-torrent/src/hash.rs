//! Magnet and info-hash parsing/normalization.
//!
//! All torrents are keyed by their v1 (20-byte) info hash rendered as 40
//! lowercase hex characters. Inputs may arrive as a magnet URI or as a raw
//! hash in 40-hex or 32-character base32 form.

use laflix_core::models::TorrentStreamRequest;
use laflix_core::{LaflixError, Result};
use librqbit::Magnet;

/// A validated torrent identity extracted from a `TorrentStreamRequest`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TorrentIdentity {
    /// Normalized v1 info hash: 40 lowercase hex characters.
    pub info_hash: String,
    /// Magnet URI suitable for `librqbit` metadata resolution.
    pub magnet: String,
    /// Optional display name carried by the magnet's `dn` parameter.
    pub display_name: Option<String>,
}

/// Normalize a raw v1 info hash to 40 lowercase hex characters.
///
/// Accepts 40 hexadecimal characters (any case) or 32 RFC 4648 base32
/// characters (case-insensitive, no padding).
pub(crate) fn normalize_info_hash(input: &str) -> Result<String> {
    let s = input.trim();
    if s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(s.to_ascii_lowercase());
    }
    if s.len() == 32 {
        if let Some(hex) = decode_base32_20(s) {
            return Ok(hex);
        }
    }
    Err(LaflixError::InvalidInput(format!(
        "invalid info hash: expected 40 hex characters or 32 base32 characters, got {} characters",
        s.len()
    )))
}

/// Decode exactly 32 base32 characters (160 bits) into 20 bytes, lowercase hex.
fn decode_base32_20(s: &str) -> Option<String> {
    if s.len() != 32 {
        return None;
    }
    let mut out = Vec::with_capacity(20);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for byte in s.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a',
            b'2'..=b'7' => byte - b'2' + 26,
            _ => return None,
        } as u32;
        acc = (acc << 5) | value;
        bits += 5;
        while bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xFF) as u8);
        }
        // Keep only the unconsumed low bits so `acc` never overflows.
        acc &= if bits == 0 { 0 } else { (1u32 << bits) - 1 };
    }
    if bits != 0 || out.len() != 20 {
        return None;
    }
    let mut hex = String::with_capacity(40);
    for b in out {
        use std::fmt::Write as _;
        let _ = write!(hex, "{b:02x}");
    }
    Some(hex)
}

/// Resolve the torrent identity for a streaming request.
///
/// `magnet` takes precedence when present and non-empty. Otherwise
/// `info_hash` is normalized and wrapped into a minimal magnet URI.
pub(crate) fn identity_from_request(req: &TorrentStreamRequest) -> Result<TorrentIdentity> {
    if let Some(raw) = req
        .magnet
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let parsed = Magnet::parse(raw)
            .map_err(|e| LaflixError::InvalidInput(format!("invalid magnet link: {e:#}")))?;
        let id20 = parsed.as_id20().ok_or_else(|| {
            LaflixError::Unsupported(
                "magnet link has only a BitTorrent v2 (btmh) info hash; a v1 (btih) info hash is required"
                    .to_string(),
            )
        })?;
        let info_hash = id20.as_string();

        // Preserve the caller's magnet (trackers, dn, so, ...) but ensure the
        // scheme prefix is lowercase: librqbit's session dispatch checks
        // `starts_with("magnet:")` literally.
        let magnet = if raw.len() >= 7 && raw[..7].eq_ignore_ascii_case("magnet:") {
            let mut canonical = String::with_capacity(raw.len());
            canonical.push_str("magnet:");
            canonical.push_str(&raw[7..]);
            canonical
        } else {
            // `Magnet::parse` also accepts a bare 40-character hex hash.
            format!("magnet:?xt=urn:btih:{info_hash}")
        };

        return Ok(TorrentIdentity {
            info_hash,
            magnet,
            display_name: parsed.name.clone(),
        });
    }

    if let Some(raw) = req
        .info_hash
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let info_hash = normalize_info_hash(raw)?;
        return Ok(TorrentIdentity {
            magnet: format!("magnet:?xt=urn:btih:{info_hash}"),
            info_hash,
            display_name: None,
        });
    }

    Err(LaflixError::InvalidInput(
        "torrent request needs a magnet link or a 40-hex/32-base32 info_hash".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEX: &str = "cfe1119f124881ca70f7306f32e292194c88c195";
    const BASE32: &str = "Z7QRDHYSJCA4U4HXGBXTFYUSDFGIRQMV";

    fn request(magnet: Option<&str>, info_hash: Option<&str>) -> TorrentStreamRequest {
        TorrentStreamRequest {
            magnet: magnet.map(str::to_owned),
            info_hash: info_hash.map(str::to_owned),
            file_index: None,
        }
    }

    #[test]
    fn normalizes_40_hex_case_insensitively() {
        assert_eq!(normalize_info_hash(HEX).unwrap(), HEX);
        assert_eq!(normalize_info_hash(&HEX.to_ascii_uppercase()).unwrap(), HEX);
        assert_eq!(normalize_info_hash(&format!("  {HEX}  ")).unwrap(), HEX);
    }

    #[test]
    fn decodes_32_base32_uppercase_and_lowercase() {
        assert_eq!(normalize_info_hash(BASE32).unwrap(), HEX);
        assert_eq!(
            normalize_info_hash(&BASE32.to_ascii_lowercase()).unwrap(),
            HEX
        );
    }

    #[test]
    fn rejects_invalid_info_hashes() {
        let too_short = "a".repeat(39);
        let too_long = "a".repeat(41);
        let bad_hex = "g".repeat(40);
        let bad_base32 = "0".repeat(32);
        let base32_with_pad = format!("{BASE32}====");
        for bad in [
            "",
            "not-a-hash",
            too_short.as_str(),
            too_long.as_str(),
            bad_hex.as_str(),
            bad_base32.as_str(),
            base32_with_pad.as_str(),
        ] {
            let err = normalize_info_hash(bad).unwrap_err();
            assert!(
                matches!(err, LaflixError::InvalidInput(_)),
                "expected InvalidInput for {bad:?}, got {err:?}"
            );
        }
    }

    #[test]
    fn parses_magnet_with_btih_and_preserves_dn() {
        let raw =
            format!("magnet:?xt=urn:btih:{HEX}&dn=The+Movie&tr=udp://tracker.example:80/announce");
        let id = identity_from_request(&request(Some(&raw), None)).unwrap();
        assert_eq!(id.info_hash, HEX);
        assert_eq!(id.magnet, raw);
        assert_eq!(id.display_name.as_deref(), Some("The Movie"));
    }

    #[test]
    fn parses_magnet_with_base32_hash() {
        let raw = format!("magnet:?xt=urn:btih:{BASE32}&dn=Movie");
        let id = identity_from_request(&request(Some(&raw), None)).unwrap();
        assert_eq!(id.info_hash, HEX);
        assert!(id.magnet.starts_with("magnet:?xt=urn:btih:"));
    }

    #[test]
    fn accepts_uppercase_magnet_scheme_and_normalizes_prefix() {
        let raw = format!("MAGNET:?xt=urn:btih:{HEX}");
        let id = identity_from_request(&request(Some(&raw), None)).unwrap();
        assert_eq!(id.info_hash, HEX);
        assert!(id.magnet.starts_with("magnet:?xt=urn:btih:"));
    }

    #[test]
    fn accepts_bare_40_hex_in_magnet_field() {
        let id = identity_from_request(&request(Some(HEX), None)).unwrap();
        assert_eq!(id.info_hash, HEX);
        assert_eq!(id.magnet, format!("magnet:?xt=urn:btih:{HEX}"));
    }

    #[test]
    fn accepts_hybrid_v1_v2_magnet_using_v1_hash() {
        let raw = format!(
            "magnet:?xt=urn:btih:{HEX}&xt=urn:btmh:1220caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e"
        );
        let id = identity_from_request(&request(Some(&raw), None)).unwrap();
        assert_eq!(id.info_hash, HEX);
    }

    #[test]
    fn rejects_v2_only_magnet() {
        let raw = "magnet:?xt=urn:btmh:1220caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e";
        let err = identity_from_request(&request(Some(raw), None)).unwrap_err();
        assert!(matches!(err, LaflixError::Unsupported(_)));
    }

    #[test]
    fn rejects_invalid_magnets_and_missing_input() {
        for bad in [
            "not a magnet",
            "http://example.com/file.torrent",
            "magnet:?dn=NoHash",
            "magnet:?xt=urn:btih:xyz",
            "",
        ] {
            let res = identity_from_request(&request(Some(bad), None));
            assert!(res.is_err(), "expected error for {bad:?}");
            assert!(matches!(res.unwrap_err(), LaflixError::InvalidInput(_)));
        }
        let err = identity_from_request(&request(None, None)).unwrap_err();
        assert!(matches!(err, LaflixError::InvalidInput(_)));
    }

    #[test]
    fn builds_magnet_from_info_hash() {
        let id = identity_from_request(&request(None, Some(BASE32))).unwrap();
        assert_eq!(id.info_hash, HEX);
        assert_eq!(id.magnet, format!("magnet:?xt=urn:btih:{HEX}"));
        assert_eq!(id.display_name, None);

        let bad = identity_from_request(&request(None, Some("nope"))).unwrap_err();
        assert!(matches!(bad, LaflixError::InvalidInput(_)));
    }

    #[test]
    fn magnet_wins_when_both_present() {
        let other = "1111111111111111111111111111111111111111";
        let raw = format!("magnet:?xt=urn:btih:{HEX}");
        let id = identity_from_request(&request(Some(&raw), Some(other))).unwrap();
        assert_eq!(id.info_hash, HEX);
    }
}
