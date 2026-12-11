//! Pure-Rust, in-memory bidirectional offline privacy redaction vault.
//!
//! Replaces sensitive spans (custom terms, private keys, JWTs, API keys, emails,
//! Chinese ID cards, Luhn bank cards, phone numbers, IPv4 addresses, and currency
//! amounts) with deterministic placeholders like `[PHONE_1]` or `[CUSTOM_1]`
//! before sending text to external tools, and losslessly restores the originals
//! when a reply returns — without ever persisting raw secrets to disk.

use std::collections::HashMap;

use crate::pii_redact::{is_valid_cn_id_card, is_valid_luhn_card};
use crate::types::{
    PrivacyVaultStatus, VaultAnonymizeResult, VaultMappingPreview, VaultRestoreResult,
};

const MAX_CUSTOM_TERMS: usize = 64;
const MAX_VAULT_MAPPINGS: usize = 2000;

/// In-memory session vault mapping raw sensitive values to deterministic placeholders.
/// Intentionally does NOT implement `Serialize` / `Deserialize` so raw secrets
/// can never be written into settings, history, or clipboard JSON files.
#[derive(Debug, Default)]
pub struct PrivacyVaultSession {
    forward: HashMap<String, String>,
    reverse: HashMap<String, String>,
    categories: HashMap<String, String>,
    counters: HashMap<String, u32>,
    order: Vec<String>,
    custom_terms: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VaultCategory {
    Custom,
    PrivateKey,
    Jwt,
    ApiKey,
    Email,
    IdCard,
    BankCard,
    Phone,
    Ipv4,
    Amount,
}

impl VaultCategory {
    fn tag_prefix(self) -> &'static str {
        match self {
            Self::Custom => "CUSTOM",
            Self::PrivateKey => "PRIVATE_KEY",
            Self::Jwt => "JWT",
            Self::ApiKey => "API_KEY",
            Self::Email => "EMAIL",
            Self::IdCard => "ID_CARD",
            Self::BankCard => "BANK_CARD",
            Self::Phone => "PHONE",
            Self::Ipv4 => "IPV4",
            Self::Amount => "AMOUNT",
        }
    }

    fn label_zh(self) -> &'static str {
        match self {
            Self::Custom => "自定义词",
            Self::PrivateKey => "私钥块",
            Self::Jwt => "JWT 令牌",
            Self::ApiKey => "接口密钥",
            Self::Email => "邮箱",
            Self::IdCard => "身份证号",
            Self::BankCard => "银行卡号",
            Self::Phone => "手机号",
            Self::Ipv4 => "IPv4 地址",
            Self::Amount => "金额",
        }
    }

    fn priority(self) -> u8 {
        match self {
            Self::Custom => 100,
            Self::PrivateKey => 95,
            Self::Jwt => 90,
            Self::ApiKey => 85,
            Self::Email => 80,
            Self::IdCard => 75,
            Self::BankCard => 70,
            Self::Phone => 65,
            Self::Ipv4 => 60,
            Self::Amount => 55,
        }
    }
}

impl PrivacyVaultSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_custom_terms(&mut self, terms: Vec<String>) {
        let mut cleaned: Vec<String> = Vec::new();
        for raw in terms {
            let trimmed = raw.trim();
            if trimmed.chars().count() < 2 {
                continue;
            }
            if !cleaned.iter().any(|existing| existing == trimmed) {
                cleaned.push(trimmed.to_string());
            }
            if cleaned.len() >= MAX_CUSTOM_TERMS {
                break;
            }
        }
        self.custom_terms = cleaned;
    }

    pub fn clear_mappings(&mut self) {
        self.forward.clear();
        self.reverse.clear();
        self.categories.clear();
        self.counters.clear();
        self.order.clear();
    }

    pub fn clear_all(&mut self) {
        self.clear_mappings();
        self.custom_terms.clear();
    }

    pub fn status(&self) -> PrivacyVaultStatus {
        let previews = self
            .order
            .iter()
            .filter_map(|placeholder| {
                let key = placeholder_inner_key(placeholder)?;
                let original = self.reverse.get(&key)?;
                let category = self
                    .categories
                    .get(placeholder)
                    .cloned()
                    .unwrap_or_else(|| "敏感信息".to_string());
                Some(VaultMappingPreview {
                    placeholder: placeholder.clone(),
                    category,
                    masked_original: mask_secret_preview(original),
                })
            })
            .collect();

        PrivacyVaultStatus {
            active_mapping_count: self.order.len(),
            custom_terms: self.custom_terms.clone(),
            previews,
        }
    }

    /// Detects sensitive spans in `input`, replaces them with deterministic
    /// placeholders like `[PHONE_1]`, and caches raw mappings in RAM.
    pub fn anonymize(&mut self, input: &str) -> VaultAnonymizeResult {
        if input.is_empty() {
            return VaultAnonymizeResult {
                masked_text: String::new(),
                replacement_count: 0,
                new_mapping_count: 0,
                status: self.status(),
            };
        }

        let chars: Vec<char> = input.chars().collect();
        let mut spans: Vec<(usize, usize, VaultCategory)> = Vec::new();

        scan_custom_terms(input, &self.custom_terms, &mut spans);
        scan_pem_private_keys(input, &mut spans);
        scan_jwts(&chars, &mut spans);
        scan_api_keys(input, &chars, &mut spans);
        scan_emails(&chars, &mut spans);
        scan_id_cards(&chars, &mut spans);
        scan_bank_cards(&chars, &mut spans);
        scan_cn_phones(&chars, &mut spans);
        scan_ipv4(&chars, &mut spans);
        scan_amounts(&chars, &mut spans);

        // Sort by priority desc, then span length desc, then start asc so higher-priority
        // and longer spans win cleanly before rejecting overlaps.
        spans.sort_by(|a, b| {
            b.2.priority()
                .cmp(&a.2.priority())
                .then_with(|| (b.1 - b.0).cmp(&(a.1 - a.0)))
                .then_with(|| a.0.cmp(&b.0))
        });

        let mut accepted: Vec<(usize, usize, VaultCategory)> = Vec::new();
        for span in spans {
            if span.0 >= span.1 || span.1 > chars.len() {
                continue;
            }
            let overlaps = accepted.iter().any(|s| span.0 < s.1 && span.1 > s.0);
            if !overlaps {
                accepted.push(span);
            }
        }
        accepted.sort_by_key(|s| s.0);

        if accepted.is_empty() {
            return VaultAnonymizeResult {
                masked_text: input.to_string(),
                replacement_count: 0,
                new_mapping_count: 0,
                status: self.status(),
            };
        }

        let mut out = String::with_capacity(input.len() + accepted.len() * 8);
        let mut cursor = 0usize;
        let mut replacement_count = 0usize;
        let mut new_mapping_count = 0usize;

        for (start, end, category) in accepted {
            if start > cursor {
                out.extend(chars[cursor..start].iter());
            }
            let raw_segment: String = chars[start..end].iter().collect();
            let (placeholder, created) = self.intern_placeholder(&raw_segment, category);
            out.push_str(&placeholder);
            replacement_count += 1;
            if created {
                new_mapping_count += 1;
            }
            cursor = end;
        }
        if cursor < chars.len() {
            out.extend(chars[cursor..].iter());
        }

        VaultAnonymizeResult {
            masked_text: out,
            replacement_count,
            new_mapping_count,
            status: self.status(),
        }
    }

    /// Restores placeholders in `input` back to their original values from RAM.
    /// Tolerates both ASCII brackets `[PHONE_1]` (case-insensitive) and full-width
    /// Chinese brackets `【PHONE_1】` often emitted by conversational replies.
    pub fn restore(&self, input: &str) -> VaultRestoreResult {
        if input.is_empty() || self.reverse.is_empty() {
            return VaultRestoreResult {
                restored_text: input.to_string(),
                restored_count: 0,
                status: self.status(),
            };
        }

        let chars: Vec<char> = input.chars().collect();
        let n = chars.len();
        let mut out = String::with_capacity(input.len());
        let mut i = 0usize;
        let mut restored_count = 0usize;

        while i < n {
            let open = chars[i];
            if open == '[' || open == '【' {
                let close = if open == '[' { ']' } else { '】' };
                let max_end = (i + 48).min(n);
                let mut found_end = None;
                for (j, ch) in chars.iter().enumerate().take(max_end).skip(i + 1) {
                    if *ch == close {
                        found_end = Some(j);
                        break;
                    }
                    if *ch == '\n' || *ch == '\r' || *ch == open {
                        break;
                    }
                }
                if let Some(end) = found_end {
                    let inner: String = chars[(i + 1)..end].iter().collect();
                    let canonical = inner.trim().to_ascii_uppercase();
                    if let Some(original) = self.reverse.get(&canonical) {
                        out.push_str(original);
                        restored_count += 1;
                        i = end + 1;
                        continue;
                    }
                }
            }
            out.push(chars[i]);
            i += 1;
        }

        VaultRestoreResult {
            restored_text: out,
            restored_count,
            status: self.status(),
        }
    }

    fn intern_placeholder(&mut self, raw: &str, category: VaultCategory) -> (String, bool) {
        if let Some(existing) = self.forward.get(raw) {
            return (existing.clone(), false);
        }

        if self.order.len() >= MAX_VAULT_MAPPINGS {
            // Evict oldest mapping to keep memory strictly bounded.
            if let Some(oldest_placeholder) = self.order.first().cloned() {
                self.order.remove(0);
                self.categories.remove(&oldest_placeholder);
                if let Some(key) = placeholder_inner_key(&oldest_placeholder) {
                    if let Some(old_raw) = self.reverse.remove(&key) {
                        self.forward.remove(&old_raw);
                    }
                }
            }
        }

        let prefix = category.tag_prefix();
        let next = self.counters.entry(prefix.to_string()).or_insert(0);
        *next = next.saturating_add(1);
        let key = format!("{prefix}_{next}");
        let placeholder = format!("[{key}]");

        self.forward.insert(raw.to_string(), placeholder.clone());
        self.reverse.insert(key, raw.to_string());
        self.categories
            .insert(placeholder.clone(), category.label_zh().to_string());
        self.order.push(placeholder.clone());
        (placeholder, true)
    }
}

fn placeholder_inner_key(placeholder: &str) -> Option<String> {
    let trimmed = placeholder.trim();
    let inner = trimmed.strip_prefix('[')?.strip_suffix(']')?;
    Some(inner.trim().to_ascii_uppercase())
}

fn mask_secret_preview(raw: &str) -> String {
    let compact: String = raw
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    let chars: Vec<char> = compact.chars().collect();
    let len = chars.len();
    if len <= 1 {
        return "*".to_string();
    }
    if len == 2 {
        return format!("{}*", chars[0]);
    }
    if len <= 5 {
        return format!("{}**{}", chars[0], chars[len - 1]);
    }
    if len <= 10 {
        let head: String = chars[..2].iter().collect();
        let tail: String = chars[(len - 2)..].iter().collect();
        return format!("{head}****{tail}");
    }
    let head: String = chars[..3].iter().collect();
    let tail: String = chars[(len - 3)..].iter().collect();
    format!("{head}****{tail}")
}

fn byte_to_char_index(text: &str, byte_idx: usize) -> usize {
    text[..byte_idx].chars().count()
}

fn scan_custom_terms(
    text: &str,
    terms: &[String],
    out: &mut Vec<(usize, usize, VaultCategory)>,
) {
    if terms.is_empty() {
        return;
    }
    let mut sorted: Vec<&String> = terms.iter().collect();
    sorted.sort_by_key(|t| std::cmp::Reverse(t.chars().count()));

    for term in sorted {
        let term_chars = term.chars().count();
        if term_chars < 2 {
            continue;
        }
        let mut from = 0usize;
        while let Some(rel) = text[from..].find(term.as_str()) {
            let byte_pos = from + rel;
            let start = byte_to_char_index(text, byte_pos);
            let end = start + term_chars;
            out.push((start, end, VaultCategory::Custom));
            from = byte_pos + term.len();
        }
    }
}

fn scan_pem_private_keys(text: &str, out: &mut Vec<(usize, usize, VaultCategory)>) {
    let mut from = 0usize;
    while let Some(rel) = text[from..].find("-----BEGIN ") {
        let start_byte = from + rel;
        let tail = &text[start_byte..];
        let Some(header_end_rel) = tail.find("PRIVATE KEY-----") else {
            from = start_byte + 11;
            continue;
        };
        let after_header = start_byte + header_end_rel + "PRIVATE KEY-----".len();
        let Some(end_rel) = text[after_header..].find("-----END ") else {
            break;
        };
        let end_begin = after_header + end_rel;
        let Some(footer_rel) = text[end_begin..].find("PRIVATE KEY-----") else {
            break;
        };
        let end_byte = end_begin + footer_rel + "PRIVATE KEY-----".len();
        let char_start = byte_to_char_index(text, start_byte);
        let char_end = byte_to_char_index(text, end_byte);
        out.push((char_start, char_end, VaultCategory::PrivateKey));
        from = end_byte;
    }
}

fn scan_jwts(chars: &[char], out: &mut Vec<(usize, usize, VaultCategory)>) {
    let n = chars.len();
    let mut i = 0usize;
    while i + 24 < n {
        if chars[i] == 'e'
            && chars[i + 1] == 'y'
            && chars[i + 2] == 'J'
            && (i == 0 || !is_jwt_char(chars[i - 1]))
        {
            let mut j = i;
            let mut dots = 0usize;
            let mut seg_lens = [0usize; 3];
            while j < n {
                let c = chars[j];
                if c == '.' {
                    if dots < 2 {
                        dots += 1;
                        j += 1;
                        continue;
                    }
                    break;
                }
                if is_jwt_char(c) {
                    seg_lens[dots] += 1;
                    j += 1;
                } else {
                    break;
                }
            }
            if dots == 2 && seg_lens[0] >= 10 && seg_lens[1] >= 10 && seg_lens[2] >= 10 {
                out.push((i, j, VaultCategory::Jwt));
                i = j;
                continue;
            }
        }
        i += 1;
    }
}

fn scan_api_keys(text: &str, chars: &[char], out: &mut Vec<(usize, usize, VaultCategory)>) {
    let prefixes = [
        ("github_pat_", 24usize),
        ("sk-", 18usize),
        ("ghp_", 18usize),
        ("gho_", 18usize),
        ("AKIA", 20usize),
        ("xoxb-", 18usize),
        ("xoxp-", 18usize),
        ("AIza", 24usize),
    ];
    for (prefix, min_len) in prefixes {
        let mut search_from = 0usize;
        while let Some(rel) = text[search_from..].find(prefix) {
            let byte_pos = search_from + rel;
            let char_start = byte_to_char_index(text, byte_pos);
            let mut char_end = char_start + prefix.chars().count();
            while char_end < chars.len() && is_token_char(chars[char_end]) {
                char_end += 1;
            }
            if char_end - char_start >= min_len {
                out.push((char_start, char_end, VaultCategory::ApiKey));
            }
            search_from = byte_pos + prefix.len();
        }
    }

    // Bearer <long-token>
    let mut search_from = 0usize;
    while let Some(rel) = text[search_from..].find("Bearer ") {
        let byte_pos = search_from + rel;
        let token_start = byte_to_char_index(text, byte_pos) + 7;
        let mut token_end = token_start;
        while token_end < chars.len() && is_token_char(chars[token_end]) {
            token_end += 1;
        }
        if token_end.saturating_sub(token_start) >= 20 {
            out.push((token_start, token_end, VaultCategory::ApiKey));
        }
        search_from = byte_pos + 7;
    }
}

fn scan_emails(chars: &[char], out: &mut Vec<(usize, usize, VaultCategory)>) {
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
                    out.push((start, end, VaultCategory::Email));
                }
            }
        }
    }
}

fn scan_id_cards(chars: &[char], out: &mut Vec<(usize, usize, VaultCategory)>) {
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
            out.push((i, i + 18, VaultCategory::IdCard));
        }
    }
}

fn scan_bank_cards(chars: &[char], out: &mut Vec<(usize, usize, VaultCategory)>) {
    let n = chars.len();
    let mut i = 0usize;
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
            out.push((i, j, VaultCategory::BankCard));
            i = j;
        } else {
            i += 1;
        }
    }
}

fn scan_cn_phones(chars: &[char], out: &mut Vec<(usize, usize, VaultCategory)>) {
    let n = chars.len();
    let mut i = 0usize;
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
                out.push((i, j, VaultCategory::Phone));
                i = j;
                continue;
            }
        }
        i += 1;
    }
}

fn scan_ipv4(chars: &[char], out: &mut Vec<(usize, usize, VaultCategory)>) {
    let n = chars.len();
    let mut i = 0usize;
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
                out.push((i, j, VaultCategory::Ipv4));
                i = j;
                continue;
            }
        }
        i += 1;
    }
}

fn scan_amounts(chars: &[char], out: &mut Vec<(usize, usize, VaultCategory)>) {
    let n = chars.len();
    let mut i = 0usize;
    while i < n {
        let c = chars[i];
        if matches!(c, '¥' | '￥' | '$' | '€' | '£') {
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
                    if j < n && chars[j] == '元' {
                        j += 1;
                    }
                }
                out.push((i, j, VaultCategory::Amount));
                i = j;
                continue;
            }
        }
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
                    out.push((i, j + 1, VaultCategory::Amount));
                    i = j + 1;
                    continue;
                }
                if matches!(chars[j], '万' | '亿') && j + 1 < n && chars[j + 1] == '元' {
                    out.push((i, j + 2, VaultCategory::Amount));
                    i = j + 2;
                    continue;
                }
            }
        }
        i += 1;
    }
}

fn is_jwt_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')
}

fn is_email_local_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-')
}

fn is_email_domain_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anonymizes_and_restores_roundtrip_with_deterministic_reuse() {
        let mut vault = PrivacyVaultSession::new();
        vault.set_custom_terms(vec!["星辰科技有限公司".to_string(), "张三".to_string()]);

        let input = "甲方：星辰科技有限公司（联系人 张三，手机 13812345678，邮箱 zhangsan@example.com），\
                     合同金额 ¥128,500.00，收款卡 6222021234567890128，身份证 11010519491231002X，\
                     服务器 10.20.30.40，密钥 sk-live-1234567890abcdef1234。再次确认手机 13812345678。";

        let masked = vault.anonymize(input);
        assert_eq!(masked.replacement_count, 10);
        assert_eq!(masked.new_mapping_count, 9);
        assert!(!masked.masked_text.contains("星辰科技有限公司"));
        assert!(!masked.masked_text.contains("张三"));
        assert!(!masked.masked_text.contains("13812345678"));
        assert!(!masked.masked_text.contains("zhangsan@example.com"));
        assert!(!masked.masked_text.contains("128,500.00"));
        assert!(!masked.masked_text.contains("6222021234567890128"));
        assert!(!masked.masked_text.contains("11010519491231002X"));
        assert!(!masked.masked_text.contains("10.20.30.40"));
        assert!(!masked.masked_text.contains("sk-live-1234567890abcdef1234"));
        assert!(masked.masked_text.contains("[CUSTOM_1]"));
        assert!(masked.masked_text.contains("[CUSTOM_2]"));
        assert!(masked.masked_text.contains("[PHONE_1]"));

        // Re-anonymizing another text reuses the same [PHONE_1] without creating duplicates.
        let second = vault.anonymize("回拨 13812345678 联系 张三");
        assert_eq!(second.masked_text, "回拨 [PHONE_1] 联系 [CUSTOM_2]");
        assert_eq!(second.new_mapping_count, 0);

        // Restoring tolerates exact ASCII, lowercase ASCII, and full-width Chinese brackets.
        let reply = "已核对【CUSTOM_1】的合同，将通知[custom_2]（电话：【 PHONE_1 】）付款[AMOUNT_1]至[bank_card_1]。";
        let restored = vault.restore(reply);
        assert_eq!(restored.restored_count, 5);
        assert_eq!(
            restored.restored_text,
            "已核对星辰科技有限公司的合同，将通知张三（电话：13812345678）付款¥128,500.00至6222021234567890128。"
        );
    }

    #[test]
    fn detects_pem_private_key_jwt_and_ignores_normal_prose() {
        let mut vault = PrivacyVaultSession::new();
        let pem = "-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA12345\n-----END RSA PRIVATE KEY-----";
        let jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
        let sample = format!("证书：\n{pem}\n令牌：{jwt}\n普通文本：PinShot v1.7.0 订单 20261211001 共 48 项");

        let res = vault.anonymize(&sample);
        assert_eq!(res.replacement_count, 2);
        assert!(res.masked_text.contains("[PRIVATE_KEY_1]"));
        assert!(res.masked_text.contains("[JWT_1]"));
        assert!(res.masked_text.contains("PinShot v1.7.0 订单 20261211001 共 48 项"));

        let restored = vault.restore(&res.masked_text);
        assert_eq!(restored.restored_text, sample);

        vault.clear_mappings();
        assert_eq!(vault.status().active_mapping_count, 0);
        let after_clear = vault.restore("[JWT_1]");
        assert_eq!(after_clear.restored_count, 0);
        assert_eq!(after_clear.restored_text, "[JWT_1]");
    }
}
