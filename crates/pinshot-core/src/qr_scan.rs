use std::collections::HashSet;
use std::time::Instant;

use crate::types::{QrDecodedItem, QrPayloadKind, QrScanResultData};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiQrInfo {
    pub ssid: String,
    pub password: String,
    pub security_type: String,
    pub hidden: bool,
}

/// Strictly allows ONLY `http://` or `https://` URLs with a valid non-empty host.
/// Rejects `javascript:`, `file:`, `data:`, `intent:`, `mailto:`, backslashes, userinfo `@`,
/// malformed IPv6 bracket hosts, invalid ports, and control chars.
pub fn is_safe_http_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return false;
    }
    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    if authority.starts_with('[') {
        let Some(end) = authority.find(']') else {
            return false;
        };
        let ipv6 = &authority[1..end];
        let after = &authority[end + 1..];
        if ipv6.is_empty() || ipv6.parse::<std::net::Ipv6Addr>().is_err() {
            return false;
        }
        if !after.is_empty() {
            let Some(port) = after.strip_prefix(':') else {
                return false;
            };
            if port.is_empty() || port.parse::<u16>().is_err() {
                return false;
            }
        }
        return true;
    }
    if authority.contains('[') || authority.contains(']') {
        return false;
    }
    let (host, port_opt) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if let Some(port) = port_opt {
        if port.is_empty() || port.parse::<u16>().is_err() {
            return false;
        }
    }
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return false;
    }
    host.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
}

/// Parses standard `WIFI:T:WPA;S:MyNet;P:Secret;H:false;;` QR payloads with full
/// backslash escape decoding (`\;`, `\:`, `\\`, `\,`, `\"`).
pub fn parse_wifi_qr_payload(raw: &str) -> Option<WifiQrInfo> {
    let trimmed = raw.trim();
    let body = if trimmed.len() >= 5 && trimmed[..5].eq_ignore_ascii_case("WIFI:") {
        &trimmed[5..]
    } else {
        return None;
    };

    let mut ssid = String::new();
    let mut password = String::new();
    let mut security_type = "WPA".to_string();
    let mut hidden = false;

    for token in split_escaped(body, ';') {
        if token.is_empty() {
            continue;
        }
        if let Some((k, v)) = split_once_escaped(&token, ':') {
            match k.to_ascii_uppercase().as_str() {
                "S" => ssid = unescape_wifi_field(&v),
                "P" => password = unescape_wifi_field(&v),
                "T" => {
                    let t = unescape_wifi_field(&v);
                    if !t.is_empty() {
                        security_type = t;
                    }
                }
                "H" => {
                    let h = unescape_wifi_field(&v).to_ascii_lowercase();
                    hidden = h == "true" || h == "1";
                }
                _ => {}
            }
        }
    }

    if ssid.is_empty() {
        return None;
    }

    Some(WifiQrInfo {
        ssid,
        password,
        security_type,
        hidden,
    })
}

pub fn parse_qr_payload(raw_value: &str, scan_type_label: &str) -> QrDecodedItem {
    let trimmed = raw_value.trim();
    let label = if scan_type_label.trim().is_empty() {
        "QR Code".to_string()
    } else {
        scan_type_label.trim().to_string()
    };

    if let Some(wifi) = parse_wifi_qr_payload(trimmed) {
        return QrDecodedItem {
            raw_value: trimmed.to_string(),
            kind: QrPayloadKind::Wifi,
            scan_type_label: label,
            display_title: format!("Wi-Fi · {}", wifi.ssid),
            wifi_ssid: wifi.ssid,
            wifi_password: wifi.password,
            safe_http_url: String::new(),
        };
    }

    if is_safe_http_url(trimmed) {
        return QrDecodedItem {
            raw_value: trimmed.to_string(),
            kind: QrPayloadKind::Url,
            scan_type_label: label,
            display_title: "网页链接".to_string(),
            wifi_ssid: String::new(),
            wifi_password: String::new(),
            safe_http_url: trimmed.to_string(),
        };
    }

    let lower = trimmed.to_ascii_lowercase();
    if let Some(mail) = lower.strip_prefix("mailto:") {
        if mail.contains('@') && !mail.contains(' ') {
            return QrDecodedItem {
                raw_value: trimmed.to_string(),
                kind: QrPayloadKind::Email,
                scan_type_label: label,
                display_title: "电子邮箱".to_string(),
                wifi_ssid: String::new(),
                wifi_password: String::new(),
                safe_http_url: String::new(),
            };
        }
    }
    if lower.starts_with("tel:") && trimmed.len() > 4 {
        return QrDecodedItem {
            raw_value: trimmed.to_string(),
            kind: QrPayloadKind::Phone,
            scan_type_label: label,
            display_title: "电话号码".to_string(),
            wifi_ssid: String::new(),
            wifi_password: String::new(),
            safe_http_url: String::new(),
        };
    }

    // Unsafe schemes (javascript:, file:, data:, intent:) downgrade safely to plain Text.
    QrDecodedItem {
        raw_value: trimmed.to_string(),
        kind: QrPayloadKind::Text,
        scan_type_label: label,
        display_title: "纯文本内容".to_string(),
        wifi_ssid: String::new(),
        wifi_password: String::new(),
        safe_http_url: String::new(),
    }
}

pub fn deduplicate_qr_items(items: Vec<QrDecodedItem>) -> Vec<QrDecodedItem> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if item.raw_value.is_empty() {
            continue;
        }
        if seen.insert(item.raw_value.clone()) {
            out.push(item);
        }
    }
    out
}

/// Decodes one or more QR codes completely offline from raw RGBA8888 pixels via `rqrr`.
pub fn decode_qr_from_rgba(rgba: &[u8], width: u32, height: u32) -> QrScanResultData {
    let started = Instant::now();
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || rgba.len() < w.saturating_mul(h).saturating_mul(4) {
        return QrScanResultData {
            items: Vec::new(),
            elapsed_ms: 0,
            error_message: "无效图像尺寸，无法识别二维码".to_string(),
        };
    }

    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| {
        let idx = (y * w + x) * 4;
        ((u32::from(rgba[idx]) * 77
            + u32::from(rgba[idx + 1]) * 150
            + u32::from(rgba[idx + 2]) * 29)
            >> 8) as u8
    });

    let grids = prepared.detect_grids();
    let mut decoded_items: Vec<QrDecodedItem> = Vec::new();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            if !content.trim().is_empty() {
                decoded_items.push(parse_qr_payload(&content, "QR Code"));
            }
        }
    }

    let items = deduplicate_qr_items(decoded_items);
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let error_message = if items.is_empty() {
        "选区内未检测到有效二维码".to_string()
    } else {
        String::new()
    };

    QrScanResultData {
        items,
        elapsed_ms,
        error_message,
    }
}

fn split_escaped(input: &str, delim: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut escaped = false;
    for ch in input.chars() {
        if escaped {
            cur.push('\\');
            cur.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == delim {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    if escaped {
        cur.push('\\');
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn split_once_escaped(input: &str, delim: char) -> Option<(String, String)> {
    let mut escaped = false;
    for (idx, ch) in input.char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == delim {
            return Some((input[..idx].to_string(), input[(idx + ch.len_utf8())..].to_string()));
        }
    }
    None
}

fn unescape_wifi_field(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_allowlist_blocks_unsafe_schemes() {
        assert!(is_safe_http_url("https://fwpt.cn/pinshot.html"));
        assert!(is_safe_http_url("http://localhost:8080/test?a=1"));
        assert!(is_safe_http_url("http://[::1]:8080/ok"));
        assert!(!is_safe_http_url("javascript:alert(1)"));
        assert!(!is_safe_http_url("file:///etc/passwd"));
        assert!(!is_safe_http_url("data:text/html,<h1>x</h1>"));
        assert!(!is_safe_http_url("https://user@evil.com"));
        assert!(!is_safe_http_url("https://bad host.com"));
        assert!(!is_safe_http_url("https://evil.com\\@fwpt.cn"));
        assert!(!is_safe_http_url("https://[::1]trailing/path"));
        assert!(!is_safe_http_url("https://example.com:99999/badport"));
        assert!(!is_safe_http_url("https://[not-ipv6]/x"));
    }

    #[test]
    fn wifi_qr_parser_decodes_escapes() {
        let info = parse_wifi_qr_payload(r"WIFI:T:WPA;S:Office\;Net\:5G;P:Pass\\Word\;1;H:true;;")
            .expect("valid wifi qr");
        assert_eq!(info.ssid, "Office;Net:5G");
        assert_eq!(info.password, r"Pass\Word;1");
        assert_eq!(info.security_type, "WPA");
        assert!(info.hidden);
    }

    #[test]
    fn payload_classification_and_dedup() {
        let u = parse_qr_payload("https://fwpt.cn/pinshot.html", "QR");
        assert_eq!(u.kind, QrPayloadKind::Url);
        assert_eq!(u.safe_http_url, "https://fwpt.cn/pinshot.html");

        let unsafe_js = parse_qr_payload("javascript:alert(1)", "QR");
        assert_eq!(unsafe_js.kind, QrPayloadKind::Text);
        assert!(unsafe_js.safe_http_url.is_empty());

        let deduped = deduplicate_qr_items(vec![u.clone(), u, unsafe_js]);
        assert_eq!(deduped.len(), 2);
    }
}
