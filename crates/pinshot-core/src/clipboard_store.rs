//! Pure-Rust Clipboard History Classification, Deduplication, Search & Pruning Engine.
//!
//! Kept 100% OS-agnostic inside `pinshot-core` so every rule is exhaustively unit-tested
//! across Windows, macOS, and Linux CI matrices.

use crate::pii_redact::{is_valid_cn_id_card, is_valid_luhn_card};
use crate::pinyin_initials::{extract_pinyin_initials, extract_pinyin_initials_alt};
use crate::types::{ClipboardEntry, ClipboardItemKind, ClipboardTextTransform};
use base64::Engine as _;
use chrono::{Datelike as _, Local, TimeZone as _, Utc};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

pub const DEFAULT_CLIPBOARD_MAX_ITEMS: usize = 200;
pub const MIN_CLIPBOARD_MAX_ITEMS: usize = 20;
pub const MAX_CLIPBOARD_MAX_ITEMS: usize = 1000;
pub const MAX_CLIPBOARD_TEXT_CHARS: usize = 64_000;
pub const CLIPBOARD_PREVIEW_CHARS: usize = 240;

fn sha256_hex_bytes(parts: &[&[u8]]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Computes a deterministic SHA-256 content hash for UTF-8 clipboard text.
pub fn compute_clipboard_text_hash(text: &str) -> String {
    sha256_hex_bytes(&[b"cb:text:v1:", text.as_bytes()])
}

/// Computes a deterministic SHA-256 content hash for raw RGBA8 clipboard image pixels.
pub fn compute_clipboard_rgba_hash(width: u32, height: u32, rgba: &[u8]) -> String {
    let w_bytes = width.to_le_bytes();
    let h_bytes = height.to_le_bytes();
    sha256_hex_bytes(&[b"cb:rgba:v1:", &w_bytes, &h_bytes, rgba])
}

/// Parses a standalone CSS/HEX/RGB/HSL color string into canonical `#RRGGBB` uppercase format.
pub fn detect_color_hex_from_text(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 48 || trimmed.contains('\n') {
        return None;
    }

    // #RGB or #RRGGBB or #RRGGBBAA
    if let Some(hex_body) = trimmed.strip_prefix('#') {
        if hex_body.len() == 3 && hex_body.bytes().all(|b| b.is_ascii_hexdigit()) {
            let b = hex_body.as_bytes();
            let expanded = format!(
                "#{}{}{}{}{}{}",
                char::from(b[0]),
                char::from(b[0]),
                char::from(b[1]),
                char::from(b[1]),
                char::from(b[2]),
                char::from(b[2])
            );
            return Some(expanded.to_ascii_uppercase());
        }
        if (hex_body.len() == 6 || hex_body.len() == 8)
            && hex_body.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(format!("#{}", hex_body[..6].to_ascii_uppercase()));
        }
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    if let Some(inner) = lower
        .strip_prefix("rgb(")
        .or_else(|| lower.strip_prefix("rgba("))
        .and_then(|s| s.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 3 || parts.len() == 4 {
            let r = parts[0].parse::<u16>().ok()?;
            let g = parts[1].parse::<u16>().ok()?;
            let b = parts[2].parse::<u16>().ok()?;
            if r <= 255 && g <= 255 && b <= 255 {
                return Some(format!("#{r:02X}{g:02X}{b:02X}"));
            }
        }
    }

    None
}

/// Classifies copied text into `Color`, `Link`, `Code`, or `Text` along with optional `#RRGGBB`.
pub fn classify_clipboard_text(text: &str) -> (ClipboardItemKind, Option<String>) {
    let trimmed = text.trim();
    if let Some(hex) = detect_color_hex_from_text(trimmed) {
        return (ClipboardItemKind::Color, Some(hex));
    }

    if !trimmed.contains(char::is_whitespace)
        && trimmed.len() >= 10
        && trimmed.len() <= 2048
        && (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
    {
        return (ClipboardItemKind::Link, None);
    }

    let line_count = trimmed.lines().count();
    let has_code_markers = trimmed.contains("function ")
        || trimmed.contains("const ")
        || trimmed.contains("import ")
        || trimmed.contains("fn ")
        || trimmed.contains("pub ")
        || trimmed.contains("class ")
        || trimmed.contains("SELECT ")
        || trimmed.contains("def ")
        || trimmed.contains("=>")
        || trimmed.contains("::")
        || (trimmed.starts_with('{') && trimmed.ends_with('}') && trimmed.contains(':'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.contains('{'))
        || (trimmed.starts_with('<') && trimmed.contains("</"));
    if has_code_markers && (line_count >= 2 || trimmed.len() >= 24) {
        return (ClipboardItemKind::Code, None);
    }

    (ClipboardItemKind::Text, None)
}

/// Builds a compact single-line / short preview excerpt from clipboard text.
pub fn make_clipboard_preview(text: &str, max_chars: usize) -> String {
    let limit = max_chars.max(24);
    let trimmed = text.trim();
    let count = trimmed.chars().count();
    if count <= limit {
        trimmed.to_string()
    } else {
        let head: String = trimmed.chars().take(limit.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

/// Clamps configured clipboard capacity to `[MIN_CLIPBOARD_MAX_ITEMS, MAX_CLIPBOARD_MAX_ITEMS]`.
pub fn clamp_clipboard_max_items(raw: usize) -> usize {
    if raw == 0 {
        DEFAULT_CLIPBOARD_MAX_ITEMS
    } else {
        raw.clamp(MIN_CLIPBOARD_MAX_ITEMS, MAX_CLIPBOARD_MAX_ITEMS)
    }
}

/// Inserts or promotes a clipboard entry by `content_hash` (preserving `pinned` & `note` on dedup)
/// and prunes excess unpinned entries beyond `max_items`, returning the evicted entries.
pub fn upsert_clipboard_entry(
    entries: &mut Vec<ClipboardEntry>,
    mut incoming: ClipboardEntry,
    max_items: usize,
) -> Vec<ClipboardEntry> {
    let limit = clamp_clipboard_max_items(max_items);
    if let Some(pos) = entries
        .iter()
        .position(|e| e.content_hash == incoming.content_hash)
    {
        let existing = entries.remove(pos);
        incoming.id = existing.id;
        incoming.pinned = existing.pinned || incoming.pinned;
        if incoming.note.trim().is_empty() && !existing.note.trim().is_empty() {
            incoming.note = existing.note;
        }
        if incoming.image_path.is_none() && existing.image_path.is_some() {
            incoming.image_path = existing.image_path;
            incoming.frame_id = existing.frame_id;
        }
        if incoming.ocr_text.trim().is_empty() && !existing.ocr_text.trim().is_empty() {
            incoming.ocr_text = existing.ocr_text;
        }
        if incoming.source_app.trim().is_empty() && !existing.source_app.trim().is_empty() {
            incoming.source_app = existing.source_app;
            incoming.source_title = existing.source_title;
        }
        incoming.created_at = existing.created_at;
        incoming.copy_count = existing.copy_count.saturating_add(1);
        // A pinned entry is never auto-burned, even when the same secret is copied again.
        if incoming.pinned {
            incoming.expires_at = None;
        }
    }

    entries.insert(0, incoming);
    prune_clipboard_entries(entries, limit)
}

/// Checks whether the foreground source app or window title matches any configured password-manager
/// / privacy-exempt application so sensitive credentials are never recorded.
pub fn is_ignored_clipboard_source(
    source_app: &str,
    source_title: &str,
    ignored_apps: &[String],
) -> bool {
    let app_low = source_app.trim().to_ascii_lowercase();
    let title_low = source_title.trim().to_ascii_lowercase();
    if app_low.is_empty() && title_low.is_empty() {
        return false;
    }
    for rule in ignored_apps {
        let needle = rule.trim().to_ascii_lowercase();
        if needle.is_empty() {
            continue;
        }
        if (!app_low.is_empty() && app_low.contains(&needle))
            || (!title_low.is_empty() && title_low.contains(&needle))
        {
            return true;
        }
    }
    false
}

/// Detects high-sensitivity secrets (private keys, API tokens, bank cards, CN ID cards,
/// and 12/24-word seed phrases) in copied text for masked preview and optional auto-burn.
pub fn detect_sensitive_clipboard_text(text: &str) -> Option<&'static str> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("-----BEGIN ") && trimmed.contains("PRIVATE KEY-----") {
        return Some("私钥凭据");
    }
    let token_prefixes = [
        "sk-",
        "ghp_",
        "gho_",
        "github_pat_",
        "AKIA",
        "AIza",
        "xoxb-",
        "xoxp-",
        "Bearer ",
    ];
    for prefix in token_prefixes {
        if let Some(pos) = trimmed.find(prefix) {
            let tail: String = trimmed[pos + prefix.len()..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                .collect();
            if tail.len() >= 14 {
                return Some("API 密钥");
            }
        }
    }
    // Single-line compact token check for bank card / CN ID card
    let digits_only: String = trimmed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    if trimmed.len() <= 32 {
        if is_valid_cn_id_card(&digits_only) {
            return Some("身份证号");
        }
        if is_valid_luhn_card(&digits_only) {
            return Some("银行卡号");
        }
    }
    // 12 or 24 space-separated lowercase English words (crypto recovery phrase pattern)
    if !trimmed.contains('\n') {
        let words: Vec<&str> = trimmed.split_whitespace().collect();
        if (words.len() == 12 || words.len() == 24)
            && words
                .iter()
                .all(|w| (3..=8).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase()))
        {
            return Some("助记词");
        }
    }
    None
}

/// Produces a star-masked preview string for sensitive clipboard entries (`sk-p••••••3a9f`).
pub fn mask_sensitive_clipboard_preview(text: &str) -> String {
    let trimmed = text.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 8 {
        return "••••••••".to_string();
    }
    let head: String = chars.iter().take(4).collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}••••••••{tail}")
}

/// Auto-burn deadline for a clipboard entry: only unpinned sensitive entries expire, and only when
/// the "burn after N seconds" setting is on (`burn_secs > 0`).
pub fn sensitive_burn_deadline(
    is_sensitive: bool,
    pinned: bool,
    burn_secs: u32,
    now_ms: u64,
) -> Option<u64> {
    (is_sensitive && !pinned && burn_secs > 0)
        .then(|| now_ms.saturating_add(u64::from(burn_secs).saturating_mul(1000)))
}

/// Evicts any unpinned clipboard entries whose `expires_at` auto-burn timestamp has elapsed.
pub fn purge_expired_clipboard_entries(
    entries: &mut Vec<ClipboardEntry>,
    now_ms: u64,
) -> Vec<ClipboardEntry> {
    let mut removed = Vec::new();
    let mut kept = Vec::with_capacity(entries.len());
    for item in entries.drain(..) {
        if !item.pinned && item.expires_at.is_some_and(|exp| exp <= now_ms) {
            removed.push(item);
        } else {
            kept.push(item);
        }
    }
    *entries = kept;
    removed
}

fn is_cjk_char(ch: char) -> bool {
    matches!(ch as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3000..=0x303F | 0xFF00..=0xFFEF)
}

/// Cleans PDF-copied text by merging mid-sentence hard line wraps, healing English hyphenated wraps
/// (`infor-\nmation` -> `information`), removing stray spaces between Chinese characters, and
/// preserving true paragraph breaks and bulleted list items.
pub fn merge_pdf_broken_lines(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut paragraphs: Vec<String> = Vec::new();
    let mut current = String::new();

    for raw_line in normalized.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
            continue;
        }
        let is_list_item = line.starts_with("- ")
            || line.starts_with("• ")
            || line.starts_with("* ")
            || (line.len() >= 3
                && line.chars().next().is_some_and(|c| c.is_ascii_digit())
                && (line.contains(". ") || line.contains("、")));
        if is_list_item && !current.is_empty() {
            paragraphs.push(std::mem::take(&mut current));
        }

        if current.is_empty() {
            current.push_str(line);
        } else if current.ends_with('-')
            && current
                .chars()
                .rev()
                .nth(1)
                .is_some_and(|c| c.is_ascii_alphabetic())
            && line.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        {
            current.pop();
            current.push_str(line);
        } else {
            let prev_last = current.chars().last().unwrap_or(' ');
            let next_first = line.chars().next().unwrap_or(' ');
            if is_cjk_char(prev_last) && is_cjk_char(next_first) {
                current.push_str(line);
            } else {
                current.push(' ');
                current.push_str(line);
            }
        }
    }
    if !current.is_empty() {
        paragraphs.push(current);
    }

    // Remove stray single spaces inserted between two CJK characters by PDF extractors
    let joined = paragraphs.join("\n\n");
    let chars: Vec<char> = joined.chars().collect();
    let mut cleaned = String::with_capacity(joined.len());
    for i in 0..chars.len() {
        if chars[i] == ' '
            && i > 0
            && i + 1 < chars.len()
            && is_cjk_char(chars[i - 1])
            && is_cjk_char(chars[i + 1])
        {
            continue;
        }
        cleaned.push(chars[i]);
    }
    cleaned
}

/// Expands dynamic snippet placeholders (`{{date}}`, `{{time}}`, `{{datetime}}`, `{{weekday}}`,
/// `{{timestamp}}`) using the current local clock so pinned templates stay fresh on every paste.
pub fn expand_snippet_variables(template: &str) -> String {
    if !template.contains("{{") {
        return template.to_string();
    }
    let now = Local::now();
    let weekday = match now.weekday() {
        chrono::Weekday::Mon => "星期一",
        chrono::Weekday::Tue => "星期二",
        chrono::Weekday::Wed => "星期三",
        chrono::Weekday::Thu => "星期四",
        chrono::Weekday::Fri => "星期五",
        chrono::Weekday::Sat => "星期六",
        chrono::Weekday::Sun => "星期日",
    };
    template
        .replace("{{date}}", &now.format("%Y-%m-%d").to_string())
        .replace("{{time}}", &now.format("%H:%M:%S").to_string())
        .replace("{{datetime}}", &now.format("%Y-%m-%d %H:%M:%S").to_string())
        .replace("{{weekday}}", weekday)
        .replace("{{timestamp}}", &now.timestamp().to_string())
}

/// Applies built-in developer & productivity text cleaners / transformers to clipboard text.
pub fn transform_clipboard_text(
    text: &str,
    transform: ClipboardTextTransform,
) -> Result<String, String> {
    match transform {
        ClipboardTextTransform::PlainText => Ok(text.replace("\r\n", "\n").trim().to_string()),
        ClipboardTextTransform::PdfMergeLines => Ok(merge_pdf_broken_lines(text)),
        ClipboardTextTransform::JsonPretty => {
            let val: serde_json::Value =
                serde_json::from_str(text.trim()).map_err(|e| format!("不是合法 JSON：{e}"))?;
            serde_json::to_string_pretty(&val).map_err(|e| format!("JSON 格式化失败：{e}"))
        }
        ClipboardTextTransform::JsonMinify => {
            let val: serde_json::Value =
                serde_json::from_str(text.trim()).map_err(|e| format!("不是合法 JSON：{e}"))?;
            serde_json::to_string(&val).map_err(|e| format!("JSON 压缩失败：{e}"))
        }
        ClipboardTextTransform::RemoveEmptyLines => {
            let normalized = text.replace("\r\n", "\n");
            let out: Vec<&str> = normalized
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|s| s.trim_end())
                .collect();
            Ok(out.join("\n"))
        }
        ClipboardTextTransform::Uppercase => Ok(text.to_uppercase()),
        ClipboardTextTransform::Lowercase => Ok(text.to_lowercase()),
        ClipboardTextTransform::Base64Encode => {
            Ok(base64::engine::general_purpose::STANDARD.encode(text.as_bytes()))
        }
        ClipboardTextTransform::Base64Decode => {
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(&compact)
                .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(&compact))
                .map_err(|e| format!("Base64 解码失败：{e}"))?;
            String::from_utf8(bytes).map_err(|_| "Base64 内容不是有效 UTF-8 文本".to_string())
        }
        ClipboardTextTransform::TimestampConvert => {
            let trimmed = text.trim();
            if let Ok(num) = trimmed.parse::<i64>() {
                let dt_utc = if trimmed.len() >= 13 {
                    Utc.timestamp_millis_opt(num).single()
                } else {
                    Utc.timestamp_opt(num, 0).single()
                }
                .ok_or_else(|| "时间戳超出有效范围".to_string())?;
                let local_dt = dt_utc.with_timezone(&Local);
                return Ok(local_dt.format("%Y-%m-%d %H:%M:%S").to_string());
            }
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
                return Ok(dt.timestamp().to_string());
            }
            if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S") {
                if let Some(local_dt) = Local.from_local_datetime(&naive).single() {
                    return Ok(local_dt.timestamp().to_string());
                }
            }
            Err("请输入 10/13 位时间戳或 YYYY-MM-DD HH:MM:SS 日期时间".to_string())
        }
    }
}

/// Evicts oldest unpinned entries so total unpinned + pinned count stays within `max_items`
/// while NEVER evicting user-pinned favorites.
pub fn prune_clipboard_entries(
    entries: &mut Vec<ClipboardEntry>,
    max_items: usize,
) -> Vec<ClipboardEntry> {
    let limit = clamp_clipboard_max_items(max_items);
    let mut removed = Vec::new();
    while entries.len() > limit {
        if let Some(last_unpinned) = entries.iter().rposition(|e| !e.pinned) {
            removed.push(entries.remove(last_unpinned));
        } else {
            break;
        }
    }
    removed
}

/// ASCII case-insensitive substring test without allocating a lowercased copy of `hay`.
/// `needle_lower` must already be ASCII-lowercased; non-ASCII bytes are compared exactly.
fn contains_ascii_case_insensitive(hay: &str, needle_lower: &str) -> bool {
    let needle = needle_lower.as_bytes();
    if needle.is_empty() {
        return true;
    }
    let hay = hay.as_bytes();
    if needle.len() > hay.len() {
        return false;
    }
    let first = needle[0];
    let first_upper = first.to_ascii_uppercase();
    hay.windows(needle.len())
        .any(|w| (w[0] == first || w[0] == first_upper) && w.eq_ignore_ascii_case(needle))
}

/// Filters clipboard entries by multi-term query (with Chinese Pinyin initials & image OCR text),
/// optional kind, optional pinned-only flag, and optional source-app filter.
/// Pinned items appear first, followed by recency (`updated_at` descending).
pub fn filter_clipboard_entries(
    entries: &[ClipboardEntry],
    query: &str,
    kind_filter: Option<ClipboardItemKind>,
    pinned_only: bool,
    source_app_filter: Option<&str>,
) -> Vec<ClipboardEntry> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    let app_needle = source_app_filter
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let mut out: Vec<ClipboardEntry> = entries
        .iter()
        .filter(|item| {
            if pinned_only && !item.pinned {
                return false;
            }
            if let Some(k) = kind_filter {
                if item.kind != k {
                    return false;
                }
            }
            if let Some(ref app_f) = app_needle {
                if !item.source_app.to_ascii_lowercase().contains(app_f) {
                    return false;
                }
            }
            if terms.is_empty() {
                return true;
            }
            // Match field by field instead of concatenating + lowercasing a combined copy of every
            // entry (up to 64K chars each) on every keystroke. Terms never contain whitespace, so
            // no match can span two fields and results are unchanged.
            let fields: [&str; 7] = [
                &item.text_content,
                &item.preview_text,
                &item.note,
                &item.ocr_text,
                &item.source_app,
                &item.source_title,
                item.color_hex.as_deref().unwrap_or(""),
            ];
            let mut initials: Option<Vec<(String, String)>> = None;
            terms.iter().all(|term| {
                if fields
                    .iter()
                    .any(|f| contains_ascii_case_insensitive(f, term))
                {
                    return true;
                }
                if term.is_empty() || !term.chars().all(|c| c.is_ascii_alphanumeric()) {
                    return false;
                }
                let computed = initials.get_or_insert_with(|| {
                    fields
                        .iter()
                        .filter(|f| !f.is_empty())
                        .map(|f| (extract_pinyin_initials(f), extract_pinyin_initials_alt(f)))
                        .collect()
                });
                computed.iter().any(|(primary, alt)| {
                    primary.contains(term.as_str()) || alt.contains(term.as_str())
                })
            })
        })
        .cloned()
        .collect();

    out.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| b.created_at.cmp(&a.created_at))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_text_entry(id: &str, text: &str, ts: u64, pinned: bool) -> ClipboardEntry {
        let (kind, color_hex) = classify_clipboard_text(text);
        ClipboardEntry {
            id: id.to_string(),
            kind,
            content_hash: compute_clipboard_text_hash(text),
            text_content: text.to_string(),
            preview_text: make_clipboard_preview(text, CLIPBOARD_PREVIEW_CHARS),
            image_path: None,
            frame_id: String::new(),
            image_width: 0,
            image_height: 0,
            byte_size: text.len() as u64,
            char_count: text.chars().count(),
            line_count: text.lines().count().max(1),
            color_hex,
            source_app: String::new(),
            source_title: String::new(),
            ocr_text: String::new(),
            is_sensitive: false,
            sensitive_label: String::new(),
            expires_at: None,
            pinned,
            note: String::new(),
            created_at: ts,
            updated_at: ts,
            copy_count: 1,
        }
    }

    #[test]
    fn classifies_colors_links_code_and_plain_text() {
        assert_eq!(
            classify_clipboard_text("#0850e0"),
            (ClipboardItemKind::Color, Some("#0850E0".to_string()))
        );
        assert_eq!(
            classify_clipboard_text("#f0a"),
            (ClipboardItemKind::Color, Some("#FF00AA".to_string()))
        );
        assert_eq!(
            classify_clipboard_text("rgb(16, 185, 129)"),
            (ClipboardItemKind::Color, Some("#10B981".to_string()))
        );
        assert_eq!(
            classify_clipboard_text("https://fwpt.cn/pinshot.html"),
            (ClipboardItemKind::Link, None)
        );
        assert_eq!(
            classify_clipboard_text("const greet = (n: string) => {\n  return n;\n};"),
            (ClipboardItemKind::Code, None)
        );
        assert_eq!(
            classify_clipboard_text("今天下午三点开会"),
            (ClipboardItemKind::Text, None)
        );
    }

    #[test]
    fn upsert_deduplicates_preserves_pin_and_note_and_prunes_unpinned() {
        let mut list = Vec::new();
        let mut first = sample_text_entry("cb_1", "hello world", 100, true);
        first.note = "常用语".to_string();
        upsert_clipboard_entry(&mut list, first, 20);
        upsert_clipboard_entry(
            &mut list,
            sample_text_entry("cb_2", "second", 200, false),
            20,
        );

        // Re-copying "hello world" moves to top, increments copy_count, preserves pin & note
        let dup = sample_text_entry("cb_dup", "hello world", 300, false);
        upsert_clipboard_entry(&mut list, dup, 20);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "cb_1");
        assert!(list[0].pinned);
        assert_eq!(list[0].note, "常用语");
        assert_eq!(list[0].copy_count, 2);
        assert_eq!(list[0].updated_at, 300);

        // Fill beyond 20 items: pinned cb_1 must NEVER be evicted
        for i in 0..25 {
            upsert_clipboard_entry(
                &mut list,
                sample_text_entry(&format!("cb_x_{i}"), &format!("item {i}"), 400 + i, false),
                20,
            );
        }
        assert_eq!(list.len(), 20);
        assert!(list.iter().any(|e| e.id == "cb_1" && e.pinned));
    }

    #[test]
    fn filter_supports_multi_term_kind_and_pinned_priority() {
        let mut a = sample_text_entry("cb_a", "https://fwpt.cn/docs", 100, false);
        a.note = "官网文档".to_string();
        let b = sample_text_entry("cb_b", "#38BDF8", 200, true);
        let c = sample_text_entry("cb_c", "普通文本说明", 300, false);
        let list = vec![c, b, a];

        // Pinned sorts first even when older than c
        let all = filter_clipboard_entries(&list, "", None, false, None);
        assert_eq!(all[0].id, "cb_b");
        assert_eq!(all[1].id, "cb_c");

        // Multi-term search matches across text + note
        let hit = filter_clipboard_entries(
            &list,
            "fwpt 文档",
            Some(ClipboardItemKind::Link),
            false,
            None,
        );
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].id, "cb_a");

        // Chinese Pinyin initials search matches `gw` / `wd` -> `官网文档`
        let py_hit = filter_clipboard_entries(&list, "gwwd", None, false, None);
        assert_eq!(py_hit.len(), 1);
        assert_eq!(py_hit[0].id, "cb_a");

        let only_pinned = filter_clipboard_entries(&list, "", None, true, None);
        assert_eq!(only_pinned.len(), 1);
        assert_eq!(only_pinned[0].id, "cb_b");
    }

    #[test]
    fn sensitive_detection_ignore_list_auto_burn_and_transforms_work() {
        let ignored = vec!["1Password".to_string(), "Bitwarden".to_string()];
        assert!(is_ignored_clipboard_source(
            "1Password.exe",
            "Vault",
            &ignored
        ));
        assert!(!is_ignored_clipboard_source(
            "Code.exe", "main.rs", &ignored
        ));

        assert_eq!(
            detect_sensitive_clipboard_text("sk-proj-1234567890abcdef123456"),
            Some("API 密钥")
        );
        assert_eq!(
            detect_sensitive_clipboard_text("-----BEGIN RSA PRIVATE KEY-----\nabc"),
            Some("私钥凭据")
        );
        assert_eq!(
            mask_sensitive_clipboard_preview("sk-proj-1234567890abcd"),
            "sk-p••••••••abcd"
        );

        let pdf = "这 是 一 段 跨 行\n的 PDF 文 本。\n\nEnglish infor-\nmation line.";
        let merged = merge_pdf_broken_lines(pdf);
        assert!(
            merged.contains("这是一段跨行的 PDF 文本。")
                || merged.contains("这是一段跨行的PDF文本。")
        );
        assert!(merged.contains("information line."));

        let pretty =
            transform_clipboard_text("{\"a\":1}", ClipboardTextTransform::JsonPretty).unwrap();
        assert!(pretty.contains('\n'));
        let b64 =
            transform_clipboard_text("pinshot", ClipboardTextTransform::Base64Encode).unwrap();
        assert_eq!(
            transform_clipboard_text(&b64, ClipboardTextTransform::Base64Decode).unwrap(),
            "pinshot"
        );
        let expanded = expand_snippet_variables("日期：{{date}} {{weekday}}");
        assert!(!expanded.contains("{{date}}"));
        assert!(expanded.contains("星期"));

        // Auto-burn purges expired unpinned sensitive items while keeping pinned ones
        let mut e1 = sample_text_entry("exp_1", "secret", 100, false);
        e1.expires_at = Some(500);
        let mut e2 = sample_text_entry("pin_2", "kept", 100, true);
        e2.expires_at = Some(500);
        let mut list = vec![e1, e2];
        let purged = purge_expired_clipboard_entries(&mut list, 600);
        assert_eq!(purged.len(), 1);
        assert_eq!(purged[0].id, "exp_1");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "pin_2");
    }

    #[test]
    fn rgba_hash_differs_on_dimension_or_pixel_change() {
        let h1 = compute_clipboard_rgba_hash(2, 1, &[1, 2, 3, 255, 4, 5, 6, 255]);
        let h2 = compute_clipboard_rgba_hash(1, 2, &[1, 2, 3, 255, 4, 5, 6, 255]);
        let h3 = compute_clipboard_rgba_hash(2, 1, &[1, 2, 3, 255, 4, 5, 7, 255]);
        assert_ne!(h1, h2);
        assert_ne!(h1, h3);
    }

    #[test]
    fn sensitive_burn_deadline_only_for_unpinned_sensitive_entries() {
        assert_eq!(
            sensitive_burn_deadline(true, false, 60, 1_000),
            Some(61_000)
        );
        assert_eq!(sensitive_burn_deadline(true, true, 60, 1_000), None);
        assert_eq!(sensitive_burn_deadline(false, false, 60, 1_000), None);
        assert_eq!(sensitive_burn_deadline(true, false, 0, 1_000), None);
    }

    #[test]
    fn recopying_a_pinned_secret_does_not_arm_auto_burn() {
        let mut entries = vec![sample_text_entry("a", "secret-token-123456", 1, true)];
        let mut again = sample_text_entry("b", "secret-token-123456", 2, false);
        again.expires_at = Some(5_000);
        upsert_clipboard_entry(&mut entries, again, 50);
        assert_eq!(entries.len(), 1);
        assert!(entries[0].pinned);
        assert_eq!(entries[0].expires_at, None);
    }

    #[test]
    fn search_matches_each_field_case_insensitively_and_by_pinyin_beyond_long_text() {
        let mut long = sample_text_entry("long", &"x".repeat(10_000), 10, false);
        long.note = "发票抬头".to_string();
        long.source_app = "WeChat".to_string();
        let mut short = sample_text_entry("short", "Hello PinShot World", 20, false);
        short.source_title = "报错日志 - Notepad".to_string();
        let list = vec![short, long];

        let ids = |q: &str| -> Vec<String> {
            filter_clipboard_entries(&list, q, None, false, None)
                .into_iter()
                .map(|e| e.id)
                .collect()
        };
        // Case-insensitive ASCII match in text and in source app
        assert_eq!(ids("pinshot"), vec!["short".to_string()]);
        assert_eq!(ids("WECHAT"), vec!["long".to_string()]);
        // Pinyin initials found in a note that sits after 10K chars of text
        assert_eq!(ids("fptt"), vec!["long".to_string()]);
        // Pinyin initials in window title, combined with an ASCII term in another field
        assert_eq!(ids("bcrz hello"), vec!["short".to_string()]);
        // All terms must match
        assert!(ids("pinshot fptt").is_empty());
        // Chinese substring still matches directly
        assert_eq!(ids("抬头"), vec!["long".to_string()]);
        assert!(contains_ascii_case_insensitive("AbC", "abc"));
        assert!(!contains_ascii_case_insensitive("ab", "abc"));
    }
}
