//! Pure RFC 9110 HTTP `Range` header parser for single byte-range media streaming
//! (`206 Partial Content` / `416 Range Not Satisfiable`) used by the `pinshot://` media handler.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HttpByteRange {
    pub start: u64,
    pub end: u64,
    pub total: u64,
}

impl HttpByteRange {
    /// Inclusive number of bytes represented by this range (`end - start + 1`).
    pub fn len(self) -> u64 {
        if self.is_empty() {
            0
        } else {
            self.end - self.start + 1
        }
    }

    /// Returns `true` when the byte range is empty or invalid.
    pub fn is_empty(self) -> bool {
        self.total == 0 || self.start > self.end || self.end >= self.total
    }

    /// Formats the RFC 9110 `Content-Range` header value (`bytes start-end/total`).
    pub fn content_range_header(self) -> String {
        format!("bytes {}-{}/{}", self.start, self.end, self.total)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeParseError {
    /// Header is missing the `bytes=` unit, uses multi-range syntax, or has non-numeric bounds.
    Malformed,
    /// Byte range cannot be satisfied for the given resource length (HTTP 416).
    Unsatisfiable,
}

fn parse_ascii_u64(raw: &str) -> Result<u64, RangeParseError> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RangeParseError::Malformed);
    }
    raw.parse::<u64>().map_err(|_| RangeParseError::Malformed)
}

/// Parses a single HTTP `Range` header against a known resource byte length (`total`).
///
/// Supported RFC 9110 forms:
/// - `bytes=start-end` (clamps `end` to `total - 1` when `end >= total`)
/// - `bytes=start-` (open-ended through `total - 1`)
/// - `bytes=-suffix` (last `suffix` bytes, clamped to `0..=total - 1`)
///
/// Multi-range headers (containing `,`), non-`bytes` units, reversed bounds (`start > end`),
/// zero-length suffix (`bytes=-0`), and out-of-bounds starts (`start >= total`) are rejected.
pub fn parse_byte_range(header: &str, total: u64) -> Result<HttpByteRange, RangeParseError> {
    let trimmed = header.trim();
    let Some((unit, spec)) = trimmed.split_once('=') else {
        return Err(RangeParseError::Malformed);
    };
    if !unit.trim().eq_ignore_ascii_case("bytes") {
        return Err(RangeParseError::Malformed);
    }
    let range_spec = spec.trim();
    if range_spec.is_empty() || range_spec.contains(',') {
        return Err(RangeParseError::Malformed);
    }
    let Some((start_raw, end_raw)) = range_spec.split_once('-') else {
        return Err(RangeParseError::Malformed);
    };
    let start_str = start_raw.trim();
    let end_str = end_raw.trim();

    if start_str.is_empty() && end_str.is_empty() {
        return Err(RangeParseError::Malformed);
    }

    if start_str.is_empty() {
        // Suffix range: bytes=-<suffix>
        let suffix = parse_ascii_u64(end_str)?;
        if total == 0 || suffix == 0 {
            return Err(RangeParseError::Unsatisfiable);
        }
        let take = suffix.min(total);
        return Ok(HttpByteRange {
            start: total - take,
            end: total - 1,
            total,
        });
    }

    let start = parse_ascii_u64(start_str)?;
    if end_str.is_empty() {
        // Open-ended range: bytes=<start>-
        if total == 0 || start >= total {
            return Err(RangeParseError::Unsatisfiable);
        }
        return Ok(HttpByteRange {
            start,
            end: total - 1,
            total,
        });
    }

    // Explicit range: bytes=<start>-<end>
    let raw_end = parse_ascii_u64(end_str)?;
    if start > raw_end {
        return Err(RangeParseError::Malformed);
    }
    if total == 0 || start >= total {
        return Err(RangeParseError::Unsatisfiable);
    }
    let end = raw_end.min(total - 1);
    Ok(HttpByteRange { start, end, total })
}

/// Parses an HTTP `Range` header and caps the returned inclusive chunk size to
/// `max_chunk_bytes` (minimum 1 byte) so large MP4 open-ended requests (`bytes=0-`)
/// never force loading an entire multi-hundred-MB file into memory at once.
pub fn parse_byte_range_capped(
    header: &str,
    total: u64,
    max_chunk_bytes: u64,
) -> Result<HttpByteRange, RangeParseError> {
    let mut range = parse_byte_range(header, total)?;
    let cap = max_chunk_bytes.max(1);
    let max_end = range.start.saturating_add(cap - 1).min(total - 1);
    if range.end > max_end {
        range.end = max_end;
    }
    Ok(range)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_explicit_open_ended_and_suffix_ranges() {
        // Explicit exact range (including WKWebView initial 2-byte probe `bytes=0-1`)
        let probe = parse_byte_range("bytes=0-1", 10_000).expect("probe range");
        assert_eq!(
            probe,
            HttpByteRange {
                start: 0,
                end: 1,
                total: 10_000,
            }
        );
        assert_eq!(probe.len(), 2);
        assert!(!probe.is_empty());
        assert_eq!(probe.content_range_header(), "bytes 0-1/10000");

        // Case-insensitive unit + surrounding whitespace
        let mid = parse_byte_range("  BYTES = 100-249 ", 1000).expect("mid range");
        assert_eq!(mid.start, 100);
        assert_eq!(mid.end, 249);
        assert_eq!(mid.len(), 150);

        // Open-ended range
        let open = parse_byte_range("bytes=500-", 1000).expect("open range");
        assert_eq!(open.start, 500);
        assert_eq!(open.end, 999);
        assert_eq!(open.len(), 500);
        assert_eq!(open.content_range_header(), "bytes 500-999/1000");

        // Suffix range (last 128 bytes)
        let suffix = parse_byte_range("bytes=-128", 1000).expect("suffix range");
        assert_eq!(suffix.start, 872);
        assert_eq!(suffix.end, 999);
        assert_eq!(suffix.len(), 128);
    }

    #[test]
    fn clamps_oversized_end_and_suffix_and_caps_chunks() {
        // End past EOF clamps to total - 1 per RFC 9110
        let clamped_end = parse_byte_range("bytes=900-99999", 1000).expect("clamped end");
        assert_eq!(clamped_end.start, 900);
        assert_eq!(clamped_end.end, 999);
        assert_eq!(clamped_end.len(), 100);

        // Suffix larger than file clamps to whole file
        let clamped_suffix = parse_byte_range("bytes=-5000", 1000).expect("clamped suffix");
        assert_eq!(clamped_suffix.start, 0);
        assert_eq!(clamped_suffix.end, 999);
        assert_eq!(clamped_suffix.len(), 1000);

        // Chunk-capped open-ended range for huge MP4 streaming
        let capped = parse_byte_range_capped("bytes=0-", 50_000_000, 2 * 1024 * 1024)
            .expect("capped open range");
        assert_eq!(capped.start, 0);
        assert_eq!(capped.end, 2 * 1024 * 1024 - 1);
        assert_eq!(capped.len(), 2 * 1024 * 1024);
        assert_eq!(capped.total, 50_000_000);
    }

    #[test]
    fn rejects_malformed_and_unsatisfiable_ranges_cleanly() {
        // Malformed syntax
        for bad in [
            "",
            "items=0-10",
            "bytes=",
            "bytes=-",
            "bytes=abc-def",
            "bytes=+0-10",
            "bytes=0-10, 20-30",
            "bytes=50-10",
            "bytes=0--5",
        ] {
            assert_eq!(
                parse_byte_range(bad, 1000),
                Err(RangeParseError::Malformed),
                "expected Malformed for {bad:?}"
            );
        }

        // Unsatisfiable (HTTP 416)
        assert_eq!(
            parse_byte_range("bytes=1000-", 1000),
            Err(RangeParseError::Unsatisfiable)
        );
        assert_eq!(
            parse_byte_range("bytes=1000-1500", 1000),
            Err(RangeParseError::Unsatisfiable)
        );
        assert_eq!(
            parse_byte_range("bytes=-0", 1000),
            Err(RangeParseError::Unsatisfiable)
        );
        assert_eq!(
            parse_byte_range("bytes=0-0", 0),
            Err(RangeParseError::Unsatisfiable)
        );
        assert_eq!(
            parse_byte_range("bytes=-10", 0),
            Err(RangeParseError::Unsatisfiable)
        );
    }
}
