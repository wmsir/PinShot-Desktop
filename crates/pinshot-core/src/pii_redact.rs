use crate::types::{OcrTextBlock, PiiCategory, PiiMatchItem, RectArea};

const ID_CARD_WEIGHTS: [u32; 17] = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
const ID_CARD_CHECKSUM: [char; 11] = ['1', '0', 'X', '9', '8', '7', '6', '5', '4', '3', '2'];

/// Scans offline OCR text blocks for sensitive PII (Chinese mobile, GB 11643-1999 ID card,
/// Luhn-verified bank card, email, IPv4, API tokens) and computes clamped proportional
/// bounding boxes ready for one-click mosaic/blur redaction.
pub fn detect_pii_in_ocr_blocks(
    blocks: &[OcrTextBlock],
    image_width: u32,
    image_height: u32,
) -> Vec<PiiMatchItem> {
    if blocks.is_empty() || image_width == 0 || image_height == 0 {
        return Vec::new();
    }

    let mut results: Vec<PiiMatchItem> = Vec::new();

    for block in blocks {
        let chars: Vec<char> = block.text.chars().collect();
        if chars.is_empty() || block.bounds.width == 0 || block.bounds.height == 0 {
            continue;
        }

        let mut spans: Vec<(usize, usize, PiiCategory, f32)> = Vec::new();
        scan_api_tokens(&chars, &mut spans);
        scan_emails(&chars, &mut spans);
        scan_ipv4(&chars, &mut spans);
        scan_id_cards(&chars, &mut spans);
        scan_bank_cards(&chars, &mut spans);
        scan_cn_phones(&chars, &mut spans);
        scan_amounts(&chars, &mut spans);

        // Prefer longer / higher-priority spans and drop overlapping sub-matches.
        spans.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| (b.1 - b.0).cmp(&(a.1 - a.0))));
        let mut accepted: Vec<(usize, usize, PiiCategory, f32)> = Vec::new();
        for span in spans {
            let overlaps = accepted.iter().any(|s| span.0 < s.1 && span.1 > s.0);
            if !overlaps {
                accepted.push(span);
            }
        }

        for (start, end, category, confidence) in accepted {
            let raw_match: String = chars[start..end].iter().collect();
            let rect = interpolate_span_rect(
                block.bounds,
                chars.len(),
                start,
                end,
                image_width,
                image_height,
            );
            results.push(PiiMatchItem {
                category,
                masked_preview: mask_preview(&raw_match),
                rect,
                confidence,
            });
        }
    }

    results
}

pub fn is_valid_cn_id_card(candidate: &str) -> bool {
    let chars: Vec<char> = candidate.chars().collect();
    if chars.len() != 18 {
        return false;
    }
    if !chars[..17].iter().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let last = chars[17].to_ascii_uppercase();
    if !(last.is_ascii_digit() || last == 'X') {
        return false;
    }

    let year: u32 = candidate[6..10].parse().unwrap_or(0);
    let month: u32 = candidate[10..12].parse().unwrap_or(0);
    let day: u32 = candidate[12..14].parse().unwrap_or(0);
    if !(1900..=2099).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return false;
    }

    let mut sum = 0u32;
    for (ch, weight) in chars.iter().take(17).zip(ID_CARD_WEIGHTS.iter()) {
        let d = (*ch as u32) - ('0' as u32);
        sum += d * *weight;
    }
    ID_CARD_CHECKSUM[(sum % 11) as usize] == last
}

pub fn is_valid_luhn_card(digits: &str) -> bool {
    if !(16..=19).contains(&digits.len()) || !digits.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    // Reject trivial all-equal sequences (e.g. 0000000000000000).
    let first = digits.as_bytes()[0];
    if digits.bytes().all(|b| b == first) {
        return false;
    }
    // Standard payment network IIN prefixes (UnionPay 62, Visa 4, MC 51-55/22-27, Amex/JCB 3).
    if !matches!(first, b'3' | b'4' | b'5' | b'6' | b'2') {
        return false;
    }
    let mut sum = 0u32;
    let mut double = false;
    for b in digits.bytes().rev() {
        let mut d = u32::from(b - b'0');
        if double {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
        double = !double;
    }
    sum.is_multiple_of(10)
}

fn scan_id_cards(chars: &[char], out: &mut Vec<(usize, usize, PiiCategory, f32)>) {
    let n = chars.len();
    if n < 18 {
        return;
    }
    for i in 0..=(n - 18) {
        if i > 0 && chars[i - 1].is_ascii_alphanumeric() {
            continue;
        }
        if i + 18 < n && chars[i + 18].is_ascii_alphanumeric() {
            continue;
        }
        let s: String = chars[i..(i + 18)].iter().collect();
        if is_valid_cn_id_card(&s) {
            out.push((i, i + 18, PiiCategory::IdCard, 0.99));
        }
    }
}

fn scan_bank_cards(chars: &[char], out: &mut Vec<(usize, usize, PiiCategory, f32)>) {
    let n = chars.len();
    let mut i = 0;
    while i < n {
        if !chars[i].is_ascii_digit() || (i > 0 && chars[i - 1].is_ascii_alphanumeric()) {
            i += 1;
            continue;
        }
        let mut j = i;
        let mut digits = String::new();
        while j < n {
            let c = chars[j];
            if c.is_ascii_digit() {
                digits.push(c);
                j += 1;
            } else if (c == ' ' || c == '-') && j + 1 < n && chars[j + 1].is_ascii_digit() {
                j += 1;
            } else {
                break;
            }
            if digits.len() > 19 {
                break;
            }
        }
        let end_boundary = j == n || !chars[j].is_ascii_alphanumeric();
        if end_boundary && is_valid_luhn_card(&digits) {
            out.push((i, j, PiiCategory::BankCard, 0.95));
            i = j;
        } else {
            i += 1;
        }
    }
}

fn scan_cn_phones(chars: &[char], out: &mut Vec<(usize, usize, PiiCategory, f32)>) {
    let n = chars.len();
    let mut i = 0;
    while i < n {
        if chars[i] != '1' || (i > 0 && chars[i - 1].is_ascii_alphanumeric()) {
            i += 1;
            continue;
        }
        let mut j = i;
        let mut digits = String::new();
        while j < n && digits.len() < 11 {
            let c = chars[j];
            if c.is_ascii_digit() {
                digits.push(c);
                j += 1;
            } else if (c == ' ' || c == '-') && (digits.len() == 3 || digits.len() == 7) {
                j += 1;
            } else {
                break;
            }
        }
        let end_boundary = j == n || !chars[j].is_ascii_alphanumeric();
        if digits.len() == 11 && end_boundary {
            let second = digits.as_bytes()[1];
            if (b'3'..=b'9').contains(&second) {
                out.push((i, j, PiiCategory::Phone, 0.94));
                i = j;
                continue;
            }
        }
        i += 1;
    }
}

fn scan_emails(chars: &[char], out: &mut Vec<(usize, usize, PiiCategory, f32)>) {
    let n = chars.len();
    for at in 1..n.saturating_sub(3) {
        if chars[at] != '@' {
            continue;
        }
        let mut start = at;
        while start > 0 && is_email_local_char(chars[start - 1]) {
            start -= 1;
        }
        let mut end = at + 1;
        while end < n && is_email_domain_char(chars[end]) {
            end += 1;
        }
        if at - start >= 1 && end - (at + 1) >= 4 {
            let domain: String = chars[(at + 1)..end].iter().collect();
            if let Some(dot) = domain.rfind('.') {
                let tld = &domain[(dot + 1)..];
                if dot >= 1 && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()) {
                    out.push((start, end, PiiCategory::Email, 0.96));
                }
            }
        }
    }
}

fn scan_ipv4(chars: &[char], out: &mut Vec<(usize, usize, PiiCategory, f32)>) {
    let n = chars.len();
    let mut i = 0;
    while i < n {
        if !chars[i].is_ascii_digit()
            || (i > 0 && (chars[i - 1].is_ascii_alphanumeric() || chars[i - 1] == '.'))
        {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && (chars[j].is_ascii_digit() || chars[j] == '.') {
            j += 1;
        }
        let end_ok = j == n || (!chars[j].is_ascii_alphanumeric() && chars[j] != '.');
        if end_ok {
            let token: String = chars[i..j].iter().collect();
            let parts: Vec<&str> = token.split('.').collect();
            if parts.len() == 4
                && parts
                    .iter()
                    .all(|p| !p.is_empty() && p.len() <= 3 && p.parse::<u8>().is_ok())
            {
                out.push((i, j, PiiCategory::Ipv4, 0.92));
                i = j;
                continue;
            }
        }
        i += 1;
    }
}

fn scan_api_tokens(chars: &[char], out: &mut Vec<(usize, usize, PiiCategory, f32)>) {
    let text: String = chars.iter().collect();
    let prefixes = ["sk-", "ghp_", "gho_", "AKIA", "xoxb-", "xoxp-"];
    for prefix in prefixes {
        let mut search_from = 0usize;
        while let Some(rel) = text[search_from..].find(prefix) {
            let byte_pos = search_from + rel;
            let char_start = text[..byte_pos].chars().count();
            let mut char_end = char_start + prefix.len();
            while char_end < chars.len() && is_token_char(chars[char_end]) {
                char_end += 1;
            }
            let min_len = if prefix == "AKIA" { 20 } else { 18 };
            if char_end - char_start >= min_len {
                out.push((char_start, char_end, PiiCategory::ApiToken, 0.98));
            }
            search_from = byte_pos + prefix.len();
        }
    }
}

fn scan_amounts(chars: &[char], out: &mut Vec<(usize, usize, PiiCategory, f32)>) {
    let n = chars.len();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        // Currency symbol prefix: ¥ / ￥ / $ followed by optional spaces and digits
        if matches!(c, '¥' | '￥' | '$') {
            let mut j = i + 1;
            while j < n && chars[j] == ' ' {
                j += 1;
            }
            let num_start = j;
            let mut has_digit = false;
            while j < n && (chars[j].is_ascii_digit() || matches!(chars[j], ',' | '.')) {
                if chars[j].is_ascii_digit() {
                    has_digit = true;
                }
                j += 1;
            }
            if has_digit && j > num_start {
                if j < n && matches!(chars[j], '元' | '万' | '亿') {
                    j += 1;
                }
                out.push((i, j, PiiCategory::Amount, 0.94));
                i = j;
                continue;
            }
        }
        // Suffix Chinese currency amount: e.g. 12,345.67元 / 5000万元 (strictly numeric before 元)
        if c.is_ascii_digit() && (i == 0 || !chars[i - 1].is_ascii_alphanumeric()) {
            let mut j = i;
            let mut dots = 0u32;
            while j < n && (chars[j].is_ascii_digit() || matches!(chars[j], ',' | '.')) {
                if chars[j] == '.' {
                    dots += 1;
                }
                j += 1;
            }
            if dots <= 1 && j > i && j < n {
                if chars[j] == '元' {
                    out.push((i, j + 1, PiiCategory::Amount, 0.91));
                    i = j + 1;
                    continue;
                }
                if matches!(chars[j], '万' | '亿') && j + 1 < n && chars[j + 1] == '元' {
                    out.push((i, j + 2, PiiCategory::Amount, 0.92));
                    i = j + 2;
                    continue;
                }
            }
        }
        i += 1;
    }
}

fn is_email_local_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-')
}

fn is_email_domain_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '-')
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')
}

fn interpolate_span_rect(
    bounds: RectArea,
    total_chars: usize,
    start: usize,
    end: usize,
    img_w: u32,
    img_h: u32,
) -> RectArea {
    let total = total_chars.max(1) as f64;
    let x_start = bounds.x as f64 + (bounds.width as f64) * (start as f64 / total);
    let x_end = bounds.x as f64 + (bounds.width as f64) * (end as f64 / total);
    let pad_x = 4.0;
    let pad_y = 2.0;

    let rx = (x_start - pad_x).floor().max(0.0) as i32;
    let ry = (bounds.y as f64 - pad_y).floor().max(0.0) as i32;
    let rx2 = (x_end + pad_x).ceil().min(img_w as f64) as i32;
    let ry2 = (bounds.y as f64 + bounds.height as f64 + pad_y)
        .ceil()
        .min(img_h as f64) as i32;

    RectArea {
        x: rx,
        y: ry,
        width: (rx2 - rx).max(1) as u32,
        height: (ry2 - ry).max(1) as u32,
    }
}

fn mask_preview(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() <= 6 {
        return "****".to_string();
    }
    let head: String = chars[..3].iter().collect();
    let tail: String = chars[(chars.len() - 3)..].iter().collect();
    format!("{head}****{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(text: &str, x: i32, y: i32, w: u32, h: u32) -> OcrTextBlock {
        OcrTextBlock {
            id: "b1".to_string(),
            text: text.to_string(),
            bounds: RectArea {
                x,
                y,
                width: w,
                height: h,
            },
            confidence: 0.99,
        }
    }

    #[test]
    fn detects_valid_id_card_luhn_phone_email_ipv4_and_tokens() {
        let blocks = vec![
            block("手机 13812345678 身份证 11010519491231002X", 10, 10, 500, 30),
            block("卡号 6222021234567890128 邮箱 admin@fwpt.cn", 10, 50, 500, 30),
            block("IP 192.168.10.25 密钥 sk-live-1234567890abcdef 金额 ¥12,800.00", 10, 90, 500, 30),
        ];
        let items = detect_pii_in_ocr_blocks(&blocks, 1000, 600);
        assert!(items.iter().any(|m| m.category == PiiCategory::Phone));
        assert!(items.iter().any(|m| m.category == PiiCategory::IdCard));
        assert!(items.iter().any(|m| m.category == PiiCategory::BankCard));
        assert!(items.iter().any(|m| m.category == PiiCategory::Email));
        assert!(items.iter().any(|m| m.category == PiiCategory::Ipv4));
        assert!(items.iter().any(|m| m.category == PiiCategory::ApiToken));
        assert!(items.iter().any(|m| m.category == PiiCategory::Amount));
    }

    #[test]
    fn rejects_invalid_checksums_and_normal_text() {
        // Invalid ID checksum (last char 0 instead of X), invalid IP octet 300, normal version & count
        let blocks = vec![
            block("错误证件 110105194912310020 坏IP 192.168.300.1", 10, 10, 400, 30),
            block("瞬贴 PinShot v1.5.0 订单号 20261207001 数量 48 件", 10, 50, 400, 30),
        ];
        let items = detect_pii_in_ocr_blocks(&blocks, 800, 400);
        assert!(items.is_empty(), "expected zero false positives, got {items:?}");
    }
}
