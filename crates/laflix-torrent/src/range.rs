//! RFC 7233 single-range `Range: bytes=...` parsing.

use axum::http::{header, HeaderMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RangeError {
    /// Syntactically invalid, non-bytes unit, or multiple ranges.
    Malformed,
    /// Well-formed but cannot select any byte of the representation.
    Unsatisfiable,
}

/// Parse a single byte range against a representation of `total_len` bytes.
///
/// Returns inclusive `(start, end)` bounds. Supports `a-b`, `a-`, and `-suffix`.
/// Per RFC 7233 an end beyond the representation is clamped to `total_len - 1`;
/// a start at or beyond the end is unsatisfiable. Any range on an empty
/// representation is unsatisfiable.
pub(crate) fn parse_range_header(
    value: &str,
    total_len: u64,
) -> std::result::Result<(u64, u64), RangeError> {
    let value = value.trim();
    let (unit, spec) = value.split_once('=').ok_or(RangeError::Malformed)?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return Err(RangeError::Malformed);
    }
    let spec = spec.trim();
    if spec.is_empty() || spec.contains(',') {
        return Err(RangeError::Malformed);
    }
    let (start_part, end_part) = spec.split_once('-').ok_or(RangeError::Malformed)?;
    if end_part.contains('-') {
        return Err(RangeError::Malformed);
    }
    if total_len == 0 {
        return Err(RangeError::Unsatisfiable);
    }

    if start_part.is_empty() {
        // Suffix range: last N bytes.
        let suffix = parse_u64_digits(end_part)?;
        if suffix == 0 {
            return Err(RangeError::Unsatisfiable);
        }
        let start = total_len.saturating_sub(suffix);
        return Ok((start, total_len - 1));
    }

    let start = parse_u64_digits(start_part)?;
    if start >= total_len {
        return Err(RangeError::Unsatisfiable);
    }
    let end = if end_part.is_empty() {
        total_len - 1
    } else {
        let raw_end = parse_u64_digits(end_part)?;
        if raw_end < start {
            return Err(RangeError::Malformed);
        }
        raw_end.min(total_len - 1)
    };
    Ok((start, end))
}

fn parse_u64_digits(s: &str) -> std::result::Result<u64, RangeError> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RangeError::Malformed);
    }
    s.parse::<u64>().map_err(|_| RangeError::Malformed)
}

/// Inspect request headers for a single `Range` header.
///
/// `Ok(None)` means no range was requested (full representation). Multiple
/// `Range` headers are treated as malformed so callers answer 416.
pub(crate) fn select_range(
    headers: &HeaderMap,
    total_len: u64,
) -> std::result::Result<Option<(u64, u64)>, RangeError> {
    let mut values = headers.get_all(header::RANGE).iter();
    let Some(first) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(RangeError::Malformed);
    }
    let raw = first.to_str().map_err(|_| RangeError::Malformed)?;
    parse_range_header(raw, total_len).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn parses_closed_open_and_suffix_ranges() {
        assert_eq!(parse_range_header("bytes=0-9", 100), Ok((0, 9)));
        assert_eq!(parse_range_header("bytes=10-", 100), Ok((10, 99)));
        assert_eq!(parse_range_header("bytes=-10", 100), Ok((90, 99)));
        assert_eq!(parse_range_header("bytes=0-0", 100), Ok((0, 0)));
        assert_eq!(parse_range_header("bytes=99-", 100), Ok((99, 99)));
    }

    #[test]
    fn clamps_end_and_oversized_suffix() {
        assert_eq!(parse_range_header("bytes=90-500", 100), Ok((90, 99)));
        assert_eq!(parse_range_header("bytes=-500", 100), Ok((0, 99)));
        assert_eq!(parse_range_header("bytes=-100", 100), Ok((0, 99)));
    }

    #[test]
    fn rejects_unsatisfiable_ranges() {
        assert_eq!(
            parse_range_header("bytes=100-", 100),
            Err(RangeError::Unsatisfiable)
        );
        assert_eq!(
            parse_range_header("bytes=200-300", 100),
            Err(RangeError::Unsatisfiable)
        );
        assert_eq!(
            parse_range_header("bytes=-0", 100),
            Err(RangeError::Unsatisfiable)
        );
        assert_eq!(
            parse_range_header("bytes=0-0", 0),
            Err(RangeError::Unsatisfiable)
        );
        assert_eq!(
            parse_range_header("bytes=-10", 0),
            Err(RangeError::Unsatisfiable)
        );
    }

    #[test]
    fn rejects_malformed_ranges() {
        for bad in [
            "",
            "bytes",
            "bytes=",
            "bytes=-",
            "items=0-1",
            "bytes=a-b",
            "bytes=0",
            "bytes=1-2-3",
            "bytes=5-1",
            "bytes=0-1,3-4",
            "bytes=+1-2",
            "bytes=1-+2",
            "bytes= 1 - 2",
            "bytes=--1",
            "bytes=1-2, ",
        ] {
            let result = parse_range_header(bad, 100);
            assert!(
                result.is_err(),
                "expected error for {bad:?}, got {result:?}"
            );
        }
    }

    #[test]
    fn accepts_case_insensitive_unit_and_outer_whitespace() {
        assert_eq!(parse_range_header("BYTES=2-3", 10), Ok((2, 3)));
        assert_eq!(parse_range_header("  bytes=2-3  ", 10), Ok((2, 3)));
    }

    #[test]
    fn selects_from_headers() {
        let mut headers = HeaderMap::new();
        assert_eq!(select_range(&headers, 10), Ok(None));

        headers.insert(header::RANGE, HeaderValue::from_static("bytes=2-4"));
        assert_eq!(select_range(&headers, 10), Ok(Some((2, 4))));

        headers.append(header::RANGE, HeaderValue::from_static("bytes=0-1"));
        assert_eq!(select_range(&headers, 10), Err(RangeError::Malformed));
    }

    #[test]
    fn rejects_non_ascii_range_header() {
        let mut headers = HeaderMap::new();
        headers.insert(header::RANGE, HeaderValue::from_bytes(&[0xff]).unwrap());
        assert_eq!(select_range(&headers, 10), Err(RangeError::Malformed));
    }
}
