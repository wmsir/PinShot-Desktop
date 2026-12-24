//! Pure-Rust BYO cloud image upload helpers: RFC 2104 HMAC-SHA256, AWS SigV4 (S3/OSS/COS/R2),
//! WebDAV URL builder, public CDN URL builder, JSON dot-path extractor, and link formatter.

use sha2::{Digest, Sha256};
use std::fmt::Write as _;

const SHA256_BLOCK_SIZE: usize = 64;

fn bytes_to_hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Computes lowercase hex SHA-256 of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    bytes_to_hex_lower(&digest)
}

/// Pure-Rust RFC 2104 HMAC-SHA256 using `sha2::Sha256`.
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k0 = [0u8; SHA256_BLOCK_SIZE];
    if key.len() > SHA256_BLOCK_SIZE {
        let hashed = Sha256::digest(key);
        k0[..32].copy_from_slice(&hashed);
    } else {
        k0[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0u8; SHA256_BLOCK_SIZE];
    let mut opad = [0u8; SHA256_BLOCK_SIZE];
    for ((pad_in, pad_out), &key_byte) in ipad.iter_mut().zip(opad.iter_mut()).zip(k0.iter()) {
        *pad_in = key_byte ^ 0x36;
        *pad_out = key_byte ^ 0x5c;
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_digest);
    let outer_digest = outer.finalize();

    let mut out = [0u8; 32];
    out.copy_from_slice(&outer_digest);
    out
}

#[derive(Debug, Clone)]
pub struct S3SigV4Input<'a> {
    pub method: &'a str,
    pub endpoint: &'a str,
    pub bucket: &'a str,
    pub object_key: &'a str,
    pub region: &'a str,
    pub access_key: &'a str,
    pub secret_key: &'a str,
    pub content_type: &'a str,
    pub payload_sha256_hex: &'a str,
    pub amz_date: &'a str,
    pub path_style: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S3SignedRequest {
    pub url: String,
    pub host: String,
    pub authorization: String,
    pub amz_date: String,
    pub payload_hash: String,
}

fn percent_encode_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for &b in segment.as_bytes() {
        let is_unreserved = matches!(
            b,
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~'
        );
        if is_unreserved {
            out.push(b as char);
        } else {
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

fn sanitize_path_segments(raw: &str, out: &mut Vec<String>) {
    for part in raw.split(['/', '\\']) {
        let cleaned: String = part.chars().filter(|c| !c.is_control()).collect();
        let trimmed = cleaned.trim();
        if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
            continue;
        }
        out.push(trimmed.to_string());
    }
}

/// Normalizes an upload object key from `path_prefix` and `file_name`, stripping leading/trailing
/// slashes, control characters, and `.` / `..` traversal segments.
pub fn normalize_object_key(path_prefix: &str, file_name: &str) -> String {
    let mut segments = Vec::new();
    sanitize_path_segments(path_prefix, &mut segments);
    sanitize_path_segments(file_name, &mut segments);
    if segments.is_empty() {
        "pinshot_image.png".to_string()
    } else {
        segments.join("/")
    }
}

fn parse_http_endpoint(endpoint: &str) -> Result<(&'static str, String, Vec<String>), String> {
    let trimmed = endpoint.trim();
    let Some((raw_scheme, rest)) = trimmed.split_once("://") else {
        return Err("图床服务地址必须以 https:// 或 http:// 开头".to_string());
    };
    let scheme = if raw_scheme.eq_ignore_ascii_case("https") {
        "https"
    } else if raw_scheme.eq_ignore_ascii_case("http") {
        "http"
    } else {
        return Err("图床服务地址必须以 https:// 或 http:// 开头".to_string());
    };

    if rest.contains('?') || rest.contains('#') {
        return Err("图床服务地址不能包含查询参数或片段标识".to_string());
    }

    let (authority_raw, path_raw) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };

    let authority = authority_raw.trim();
    if authority.is_empty()
        || authority.starts_with(':')
        || authority.contains('@')
        || authority.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("图床服务地址主机名格式无效".to_string());
    }

    let authority_lower = authority.to_ascii_lowercase();
    let normalized_authority = match scheme {
        "https" => authority_lower
            .strip_suffix(":443")
            .filter(|h| !h.is_empty())
            .unwrap_or(&authority_lower)
            .to_string(),
        "http" => authority_lower
            .strip_suffix(":80")
            .filter(|h| !h.is_empty())
            .unwrap_or(&authority_lower)
            .to_string(),
        _ => authority_lower,
    };

    let mut base_segments = Vec::new();
    sanitize_path_segments(path_raw, &mut base_segments);
    Ok((scheme, normalized_authority, base_segments))
}

fn is_valid_amz_date(amz_date: &str) -> bool {
    let b = amz_date.as_bytes();
    b.len() == 16
        && b[8] == b'T'
        && b[15] == b'Z'
        && b[0..8].iter().all(u8::is_ascii_digit)
        && b[9..15].iter().all(u8::is_ascii_digit)
}

/// Signs an S3-compatible PUT request using AWS Signature Version 4 (compatible with AWS S3,
/// Cloudflare R2, Aliyun OSS, Tencent COS, MinIO, and Backblaze B2).
pub fn sign_s3_put_request(input: &S3SigV4Input<'_>) -> Result<S3SignedRequest, String> {
    let (scheme, authority, base_segments) = parse_http_endpoint(input.endpoint)?;

    let bucket = input.bucket.trim();
    if bucket.is_empty()
        || bucket.contains('/')
        || bucket.contains('\\')
        || bucket.contains("..")
        || bucket.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("S3 存储桶名称无效".to_string());
    }

    let access_key = input.access_key.trim();
    let secret_key = input.secret_key.trim();
    if access_key.is_empty() || secret_key.is_empty() {
        return Err("请填写完整的 Access Key 与 Secret Key".to_string());
    }

    let amz_date = input.amz_date.trim();
    if !is_valid_amz_date(amz_date) {
        return Err("amz_date 格式必须为 YYYYMMDDTHHMMSSZ".to_string());
    }
    let date_stamp = &amz_date[0..8];

    let payload_raw = input.payload_sha256_hex.trim();
    if payload_raw.is_empty() {
        return Err("payload_sha256_hex 不能为空".to_string());
    }
    let payload_hash = if payload_raw.eq_ignore_ascii_case("UNSIGNED-PAYLOAD") {
        "UNSIGNED-PAYLOAD".to_string()
    } else {
        payload_raw.to_ascii_lowercase()
    };

    let method = {
        let m = input.method.trim();
        if m.is_empty() {
            "PUT".to_string()
        } else {
            m.to_ascii_uppercase()
        }
    };
    let region = {
        let r = input.region.trim();
        if r.is_empty() {
            "auto"
        } else {
            r
        }
    };
    let _ = input.content_type;

    let normalized_key = normalize_object_key("", input.object_key);
    let mut uri_segments = base_segments;
    let host = if input.path_style {
        uri_segments.push(bucket.to_string());
        authority
    } else {
        format!("{}.{}", bucket.to_ascii_lowercase(), authority)
    };
    for seg in normalized_key.split('/') {
        if !seg.is_empty() {
            uri_segments.push(seg.to_string());
        }
    }

    let encoded_path = uri_segments
        .iter()
        .map(|s| percent_encode_segment(s))
        .collect::<Vec<_>>()
        .join("/");
    let canonical_uri = format!("/{encoded_path}");
    let url = format!("{scheme}://{host}{canonical_uri}");

    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_headers =
        format!("host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n");
    let canonical_request =
        format!("{method}\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}");

    let credential_scope = format!("{date_stamp}/{region}/s3/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );

    let k_secret = format!("AWS4{secret_key}");
    let k_date = hmac_sha256(k_secret.as_bytes(), date_stamp.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, b"s3");
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = bytes_to_hex_lower(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));

    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={access_key}/{credential_scope}, SignedHeaders={signed_headers}, Signature={signature}"
    );

    Ok(S3SignedRequest {
        url,
        host,
        authorization,
        amz_date: amz_date.to_string(),
        payload_hash,
    })
}

/// Builds a sanitized WebDAV PUT URL from an `http(s)://` endpoint, prefix, and filename.
pub fn build_webdav_put_url(
    endpoint: &str,
    path_prefix: &str,
    file_name: &str,
) -> Result<String, String> {
    let (scheme, authority, mut segments) = parse_http_endpoint(endpoint)?;
    let object_key = normalize_object_key(path_prefix, file_name);
    for seg in object_key.split('/') {
        if !seg.is_empty() {
            segments.push(seg.to_string());
        }
    }
    let encoded = segments
        .iter()
        .map(|s| percent_encode_segment(s))
        .collect::<Vec<_>>()
        .join("/");
    Ok(format!("{scheme}://{authority}/{encoded}"))
}

/// Builds ordered WebDAV parent collection URLs (with trailing `/`) that must exist before
/// `PUT`ting `file_name` under `endpoint` + `path_prefix` (excludes the endpoint's own base path
/// and the final leaf file segment). Used to issue `MKCOL` automatically on Synology / Nutstore /
/// Nextcloud / Alist when a target folder does not yet exist.
pub fn build_webdav_mkcol_urls(
    endpoint: &str,
    path_prefix: &str,
    file_name: &str,
) -> Result<Vec<String>, String> {
    let (scheme, authority, base_segments) = parse_http_endpoint(endpoint)?;
    let object_key = normalize_object_key(path_prefix, file_name);
    let key_segments: Vec<&str> = object_key.split('/').filter(|s| !s.is_empty()).collect();
    if key_segments.len() <= 1 {
        return Ok(Vec::new());
    }

    let mut cur_segments = base_segments;
    let mut urls = Vec::with_capacity(key_segments.len() - 1);
    for dir_seg in &key_segments[..key_segments.len() - 1] {
        cur_segments.push((*dir_seg).to_string());
        let encoded = cur_segments
            .iter()
            .map(|s| percent_encode_segment(s))
            .collect::<Vec<_>>()
            .join("/");
        urls.push(format!("{scheme}://{authority}/{encoded}/"));
    }
    Ok(urls)
}

/// Returns `true` strictly for PinShot's internal UUID/timestamp-prefixed cache filenames
/// (`hist_`, `rec_`, `gif_`, `vgif_`, `seggif_`, `cov_`, `cb_`, `tx_`, `trim_`) with known media
/// extensions, guaranteeing orphan cleanup never deletes arbitrary user files inside a shared
/// Cloud Drive or NAS folder.
pub fn is_pinshot_managed_cache_filename(name: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "hist_", "photo_", "rec_", "gif_", "vgif_", "seggif_", "cov_", "cb_", "tx_", "trim_",
    ];
    const EXTS: &[&str] = &[".png", ".jpg", ".jpeg", ".webp", ".gif", ".mp4", ".webm", ".mp3"];

    let lower = name.trim().to_ascii_lowercase();
    // Whisper temporary chunk files (e.g. `wh_<uuid>.wav`, `wh_<uuid>.wh_out.json`, `wh_<uuid>.wh_out.srt`)
    if lower.starts_with("wh_") {
        for wh_ext in [".wav", ".wh_out.json", ".wh_out.srt"] {
            if let Some(stem) = lower.strip_suffix(wh_ext) {
                let tail = &stem[3..];
                return tail.len() >= 8
                    && tail.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
            }
        }
        return false;
    }

    // Video Studio sidecar metadata files (e.g. `rec_<id>.mp4.pinshot-rec.json`, `rec_<id>.mp4.pinshot-studio.json`)
    if lower.starts_with("rec_") {
        for sidecar_ext in [
            ".mp4.pinshot-rec.json",
            ".mp4.pinshot-studio.json",
            ".webm.pinshot-rec.json",
            ".webm.pinshot-studio.json",
        ] {
            if let Some(stem) = lower.strip_suffix(sidecar_ext) {
                let tail = &stem[4..];
                return tail.len() >= 8
                    && tail.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
            }
        }
    }

    let Some(matched_ext) = EXTS.iter().find(|ext| lower.ends_with(*ext)) else {
        return false;
    };
    let stem = &lower[..lower.len() - matched_ext.len()];
    let Some(matched_prefix) = PREFIXES.iter().find(|p| stem.starts_with(*p)) else {
        return false;
    };
    let tail = &stem[matched_prefix.len()..];
    tail.len() >= 8 && tail.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Builds the public CDN/asset URL when a valid `public_base_url` is configured,
/// otherwise falling back to `fallback_put_url`.
pub fn build_public_asset_url(
    public_base_url: &str,
    fallback_put_url: &str,
    object_key: &str,
) -> String {
    let base_trimmed = public_base_url.trim();
    let lower = base_trimmed.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        let base_clean = base_trimmed.trim_end_matches('/');
        let normalized = normalize_object_key("", object_key);
        let encoded = normalized
            .split('/')
            .filter(|s| !s.is_empty())
            .map(percent_encode_segment)
            .collect::<Vec<_>>()
            .join("/");
        return format!("{base_clean}/{encoded}");
    }
    fallback_put_url.trim().to_string()
}

fn lookup_json_path(json: &serde_json::Value, dot_path: &str) -> Option<String> {
    let mut current = json;
    for raw_part in dot_path.split('.') {
        let part = raw_part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some(bracket_idx) = part.find('[') {
            let key = &part[..bracket_idx];
            if !key.is_empty() {
                current = current.get(key)?;
            }
            let mut rest = &part[bracket_idx..];
            while let Some(after_open) = rest.strip_prefix('[') {
                let close_idx = after_open.find(']')?;
                let idx_str = after_open[..close_idx].trim();
                let arr_idx: usize = idx_str.parse().ok()?;
                current = current.get(arr_idx)?;
                rest = &after_open[close_idx + 1..];
            }
        } else if current.is_array() {
            let arr_idx: usize = part.parse().ok()?;
            current = current.get(arr_idx)?;
        } else {
            current = current.get(part)?;
        }
    }

    current
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Extracts a string value from a JSON object using dot/bracket paths such as
/// `data.url`, `url`, `data.links.url`, `data.0.url`, or `data[0].url`.
/// Falls back to common response keys (`url`, `data.url`, `data.link`) when `dot_path` is blank.
pub fn extract_json_dot_path(json: &serde_json::Value, dot_path: &str) -> Option<String> {
    let trimmed = dot_path.trim();
    if !trimmed.is_empty() {
        return lookup_json_path(json, trimmed);
    }
    for candidate in ["url", "data.url", "data.link", "data.links.url", "link"] {
        if let Some(found) = lookup_json_path(json, candidate) {
            return Some(found);
        }
    }
    None
}

fn escape_html_attr(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Formats an uploaded image URL into Markdown (`![alt](url)`), HTML (`<img ... />`), or plain URL.
pub fn format_uploaded_link(url: &str, format: &str, alt_text: &str) -> String {
    let clean_url = url.trim();
    let clean_alt = if alt_text.trim().is_empty() {
        "PinShot"
    } else {
        alt_text.trim()
    };

    match format.trim().to_ascii_lowercase().as_str() {
        "html" => format!(
            "<img src=\"{}\" alt=\"{}\" />",
            escape_html_attr(clean_url),
            escape_html_attr(clean_alt)
        ),
        "url" | "raw" | "plain" => clean_url.to_string(),
        _ => {
            let safe_alt: String = clean_alt
                .chars()
                .filter(|c| !matches!(c, '\r' | '\n'))
                .map(|c| match c {
                    '[' => '(',
                    ']' => ')',
                    other => other,
                })
                .collect();
            format!("![{safe_alt}]({clean_url})")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc4231_hmac_sha256_vectors_match_exactly() {
        // RFC 4231 Test Case 1
        let tc1 = hmac_sha256(&[0x0bu8; 20], b"Hi There");
        assert_eq!(
            bytes_to_hex_lower(&tc1),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );

        // RFC 4231 Test Case 2
        let tc2 = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            bytes_to_hex_lower(&tc2),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );

        // RFC 4231 Test Case 6 (key longer than 64-byte SHA-256 block size)
        let tc6 = hmac_sha256(
            &[0xaau8; 131],
            b"Test Using Larger Than Block-Size Key - Hash Key First",
        );
        assert_eq!(
            bytes_to_hex_lower(&tc6),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn sign_s3_put_request_verifies_path_style_and_virtual_hosted_signatures() {
        let payload_hash = sha256_hex(b"hello-pinshot");
        assert_eq!(
            payload_hash,
            "37081484f0547d5b75fa6b1950ccb7a2248e10e677d24b9f904277cfdce0d1ec"
        );

        // Path-style with custom port and CJK + space filename
        let path_signed = sign_s3_put_request(&S3SigV4Input {
            method: "PUT",
            endpoint: "https://s3.example.com:9000/",
            bucket: "my-bucket",
            object_key: "/pinshot/2026/截图 1.png",
            region: "us-east-1",
            access_key: "AKIAIOSFODNN7EXAMPLE",
            secret_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY",
            content_type: "image/png",
            payload_sha256_hex: &payload_hash,
            amz_date: "20261208T120000Z",
            path_style: true,
        })
        .expect("path-style signing");

        assert_eq!(path_signed.host, "s3.example.com:9000");
        assert_eq!(
            path_signed.url,
            "https://s3.example.com:9000/my-bucket/pinshot/2026/%E6%88%AA%E5%9B%BE%201.png"
        );
        assert_eq!(
            path_signed.authorization,
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20261208/us-east-1/s3/aws4_request, SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature=95e958e42ba2830eb38139f4f3e7fbb9d3cda0ef4407b07a11a3bf1887b33e32"
        );

        // Virtual-hosted style
        let vh_signed = sign_s3_put_request(&S3SigV4Input {
            method: "PUT",
            endpoint: "https://s3.example.com",
            bucket: "my-bucket",
            object_key: "pinshot/demo.png",
            region: "us-east-1",
            access_key: "AKIAIOSFODNN7EXAMPLE",
            secret_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY",
            content_type: "image/png",
            payload_sha256_hex: &payload_hash,
            amz_date: "20261208T120000Z",
            path_style: false,
        })
        .expect("virtual-hosted signing");

        assert_eq!(vh_signed.host, "my-bucket.s3.example.com");
        assert_eq!(vh_signed.url, "https://my-bucket.s3.example.com/pinshot/demo.png");
        assert_eq!(
            vh_signed.authorization,
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20261208/us-east-1/s3/aws4_request, SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature=e931a3f24e657ac277130067d70d4721d9da36687a6782dd094123c053e7a628"
        );

        // Explicit default ports (:443 for https, :80 for http) must normalize cleanly to match wire Host
        let vh_default_port = sign_s3_put_request(&S3SigV4Input {
            method: "PUT",
            endpoint: "https://s3.example.com:443",
            bucket: "my-bucket",
            object_key: "pinshot/demo.png",
            region: "us-east-1",
            access_key: "AKIAIOSFODNN7EXAMPLE",
            secret_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY",
            content_type: "image/png",
            payload_sha256_hex: &payload_hash,
            amz_date: "20261208T120000Z",
            path_style: false,
        })
        .expect("default https port signing");
        assert_eq!(vh_default_port, vh_signed);

        let http_default_port = sign_s3_put_request(&S3SigV4Input {
            method: "PUT",
            endpoint: "http://minio.local:80/",
            bucket: "my-bucket",
            object_key: "pinshot/demo.png",
            region: "us-east-1",
            access_key: "AKIAIOSFODNN7EXAMPLE",
            secret_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY",
            content_type: "image/png",
            payload_sha256_hex: &payload_hash,
            amz_date: "20261208T120000Z",
            path_style: true,
        })
        .expect("default http port signing");
        assert_eq!(http_default_port.host, "minio.local");
        assert_eq!(http_default_port.url, "http://minio.local/my-bucket/pinshot/demo.png");

        // Non-HTTP scheme must be rejected
        assert!(sign_s3_put_request(&S3SigV4Input {
            method: "PUT",
            endpoint: "ftp://s3.example.com",
            bucket: "my-bucket",
            object_key: "demo.png",
            region: "auto",
            access_key: "ak",
            secret_key: "sk",
            content_type: "image/png",
            payload_sha256_hex: &payload_hash,
            amz_date: "20261208T120000Z",
            path_style: true,
        })
        .is_err());
    }

    #[test]
    fn normalize_object_key_and_webdav_public_urls_sanitize_traversal() {
        assert_eq!(
            normalize_object_key("/pinshot/2026/", "../../secret\\a.png"),
            "pinshot/2026/secret/a.png"
        );
        assert_eq!(normalize_object_key("///", "../."), "pinshot_image.png");

        let dav_url = build_webdav_put_url(
            "https://dav.example.com/remote.php/dav/files/user/",
            "/pinshot/../images/",
            "截图 01.png",
        )
        .expect("webdav url");
        assert_eq!(
            dav_url,
            "https://dav.example.com/remote.php/dav/files/user/pinshot/images/%E6%88%AA%E5%9B%BE%2001.png"
        );
        assert!(build_webdav_put_url("file:///etc/passwd", "p", "a.png").is_err());

        assert_eq!(
            build_public_asset_url("https://cdn.example.com/", &dav_url, "pinshot/截图 01.png"),
            "https://cdn.example.com/pinshot/%E6%88%AA%E5%9B%BE%2001.png"
        );
        assert_eq!(
            build_public_asset_url("", &dav_url, "pinshot/a.png"),
            dav_url
        );
    }

    #[test]
    fn json_dot_path_and_link_formatting_handle_nested_arrays_and_escaping() {
        let payload = serde_json::json!({
            "data": {
                "url": "https://img.example.com/a.png",
                "links": { "url": "https://img.example.com/b.png" },
                "items": [
                    { "url": "https://img.example.com/c.png" }
                ]
            }
        });
        assert_eq!(
            extract_json_dot_path(&payload, "data.url").as_deref(),
            Some("https://img.example.com/a.png")
        );
        assert_eq!(
            extract_json_dot_path(&payload, "data.links.url").as_deref(),
            Some("https://img.example.com/b.png")
        );
        assert_eq!(
            extract_json_dot_path(&payload, "data.items.0.url").as_deref(),
            Some("https://img.example.com/c.png")
        );
        assert_eq!(
            extract_json_dot_path(&payload, "data.items[0].url").as_deref(),
            Some("https://img.example.com/c.png")
        );
        // Blank path falls back to common keys (data.url)
        assert_eq!(
            extract_json_dot_path(&payload, "  ").as_deref(),
            Some("https://img.example.com/a.png")
        );

        assert_eq!(
            format_uploaded_link("https://img.example.com/a.png", "markdown", "截图[1]"),
            "![截图(1)](https://img.example.com/a.png)"
        );
        assert_eq!(
            format_uploaded_link(
                "https://img.example.com/a.png?x=1&y=2",
                "html",
                "\"演示\" <图>"
            ),
            "<img src=\"https://img.example.com/a.png?x=1&amp;y=2\" alt=\"&quot;演示&quot; &lt;图&gt;\" />"
        );
        assert_eq!(
            format_uploaded_link("https://img.example.com/a.png", "url", "ignored"),
            "https://img.example.com/a.png"
        );
    }

    #[test]
    fn webdav_mkcol_urls_s3_get_and_managed_cache_filename_guard_work() {
        let cols = build_webdav_mkcol_urls(
            "https://dav.jianguoyun.com/dav/",
            "PinShot/clipboard",
            "images/cb_12345678.png",
        )
        .expect("mkcol urls");
        assert_eq!(
            cols,
            vec![
                "https://dav.jianguoyun.com/dav/PinShot/",
                "https://dav.jianguoyun.com/dav/PinShot/clipboard/",
                "https://dav.jianguoyun.com/dav/PinShot/clipboard/images/",
            ]
        );
        assert!(build_webdav_mkcol_urls("https://dav.jianguoyun.com/dav", "", "root.png")
            .unwrap()
            .is_empty());

        let get_signed = sign_s3_put_request(&S3SigV4Input {
            method: "GET",
            endpoint: "https://s3.example.com",
            bucket: "pinshot-nas",
            object_key: "pinshot/clipboard/clipboard.json",
            region: "auto",
            access_key: "AKTEST",
            secret_key: "SKTEST",
            content_type: "application/json",
            payload_sha256_hex: &sha256_hex(b""),
            amz_date: "20261212T120000Z",
            path_style: true,
        })
        .expect("s3 get sign");
        assert_eq!(
            get_signed.url,
            "https://s3.example.com/pinshot-nas/pinshot/clipboard/clipboard.json"
        );
        assert!(get_signed.authorization.starts_with("AWS4-HMAC-SHA256 Credential=AKTEST/"));

        assert!(is_pinshot_managed_cache_filename("hist_0123456789abcdef.png"));
        assert!(is_pinshot_managed_cache_filename("cb_abcdef123456.png"));
        assert!(is_pinshot_managed_cache_filename("rec_20261212_235959.mp4"));
        assert!(is_pinshot_managed_cache_filename("rec_20261212_235959.mp4.pinshot-rec.json"));
        assert!(is_pinshot_managed_cache_filename("rec_20261212_235959.mp4.pinshot-studio.json"));
        assert!(is_pinshot_managed_cache_filename("rec_20261212_235959.webm.pinshot-rec.json"));
        assert!(is_pinshot_managed_cache_filename("rec_20261212_235959.webm.pinshot-studio.json"));
        assert!(!is_pinshot_managed_cache_filename("PinShot_Shot_20261212_235959.png"));
        assert!(!is_pinshot_managed_cache_filename("family_photo.jpg"));
        assert!(!is_pinshot_managed_cache_filename("clipboard.json"));
        assert!(!is_pinshot_managed_cache_filename("random.pinshot-rec.json"));
        assert!(!is_pinshot_managed_cache_filename("rec_notes.txt"));
    }
}
