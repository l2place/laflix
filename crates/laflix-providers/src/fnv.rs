//! Small deterministic hash helpers used to build stable candidate ids.
//!
//! FNV-1a 64-bit is not cryptographic and is not used for security — only to
//! derive an 8-hex-character suffix that is stable across runs and platforms.

const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a 64-bit hash of the UTF-8 bytes of `input`.
pub fn fnv1a64(input: &str) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    for byte in input.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

/// First 8 hex characters of the FNV-1a 64-bit hash of `input`.
pub fn short_hash(input: &str) -> String {
    let full = format!("{:016x}", fnv1a64(input));
    full[..8].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv1a64_matches_published_vectors() {
        assert_eq!(fnv1a64(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a64("a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a64("foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn short_hash_is_eight_lowercase_hex_chars_and_deterministic() {
        let a = short_hash("magnet:?xt=urn:btih:abc");
        let b = short_hash("magnet:?xt=urn:btih:abc");
        assert_eq!(a, b);
        assert_eq!(a.len(), 8);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        let full = format!("{:016x}", fnv1a64("magnet:?xt=urn:btih:abc"));
        assert_eq!(a, full[..8]);
        assert_ne!(a, short_hash("magnet:?xt=urn:btih:abd"));
    }
}
