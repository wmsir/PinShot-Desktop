//! Pure-Rust Clipboard History Classification, Deduplication, Search & Pruning Engine.
//!
//! Kept 100% OS-agnostic inside `pinshot-core` so every rule is exhaustively unit-tested
//! across Windows, macOS, and Linux CI matrices.

use crate::types::{ClipboardEntry, ClipboardItemKind};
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
            return Some(format!("#{}", &hex_body[..6].to_ascii_uppercase()));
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
        incoming.created_at = existing.created_at;
        incoming.copy_count = existing.copy_count.saturating_add(1);
    }

    entries.insert(0, incoming);
    prune_clipboard_entries(entries, limit)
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

/// Filters clipboard entries by multi-term query, optional kind, and optional pinned-only flag.
/// Pinned items appear first, followed by recency (`updated_at` descending).
pub fn filter_clipboard_entries(
    entries: &[ClipboardEntry],
    query: &str,
    kind_filter: Option<ClipboardItemKind>,
    pinned_only: bool,
) -> Vec<ClipboardEntry> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect();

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
            if terms.is_empty() {
                return true;
            }
            let hay = format!(
                "{} {} {} {}",
                item.text_content,
                item.preview_text,
                item.note,
                item.color_hex.as_deref().unwrap_or("")
            )
            .to_ascii_lowercase();
            terms.iter().all(|term| hay.contains(term))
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
        upsert_clipboard_entry(&mut list, sample_text_entry("cb_2", "second", 200, false), 20);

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
        let all = filter_clipboard_entries(&list, "", None, false);
        assert_eq!(all[0].id, "cb_b");
        assert_eq!(all[1].id, "cb_c");

        // Multi-term search matches across text + note
        let hit = filter_clipboard_entries(&list, "fwpt 文档", Some(ClipboardItemKind::Link), false);
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].id, "cb_a");

        let only_pinned = filter_clipboard_entries(&list, "", None, true);
        assert_eq!(only_pinned.len(), 1);
        assert_eq!(only_pinned[0].id, "cb_b");
    }

    #[test]
    fn rgba_hash_differs_on_dimension_or_pixel_change() {
        let h1 = compute_clipboard_rgba_hash(2, 1, &[1, 2, 3, 255, 4, 5, 6, 255]);
        let h2 = compute_clipboard_rgba_hash(1, 2, &[1, 2, 3, 255, 4, 5, 6, 255]);
        let h3 = compute_clipboard_rgba_hash(2, 1, &[1, 2, 3, 255, 4, 5, 7, 255]);
        assert_ne!(h1, h2);
        assert_ne!(h1, h3);
    }
}
