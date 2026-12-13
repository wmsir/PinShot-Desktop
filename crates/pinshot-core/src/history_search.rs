//! Pure-Rust Unicode-safe full-text history search and excerpt extraction for 瞬贴 PinShot.

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Extracts a concise excerpt around the earliest case-insensitive match of any search term.
///
/// All slicing occurs strictly on `char` indices (with an explicit byte-to-char mapping over
/// Unicode lowercasing), so multi-byte CJK characters, emoji, and variable-width case folds
/// can never panic.
pub fn extract_search_snippet(text: &str, terms: &[String], radius_chars: usize) -> String {
    let collapsed = collapse_whitespace(text);
    if collapsed.is_empty() {
        return String::new();
    }

    let radius = radius_chars.max(1);
    let chars: Vec<char> = collapsed.chars().collect();

    let mut lowered = String::with_capacity(collapsed.len());
    let mut byte_to_char_idx: Vec<usize> = Vec::with_capacity(collapsed.len());
    for (char_idx, &ch) in chars.iter().enumerate() {
        for lc in ch.to_lowercase() {
            let prev_len = lowered.len();
            lowered.push(lc);
            for _ in prev_len..lowered.len() {
                byte_to_char_idx.push(char_idx);
            }
        }
    }

    let mut best_match: Option<(usize, usize)> = None;
    for term in terms {
        let needle = term.trim().to_lowercase();
        if needle.is_empty() {
            continue;
        }
        if let Some(byte_pos) = lowered.find(&needle) {
            let start_char = byte_to_char_idx[byte_pos];
            let last_byte = (byte_pos + needle.len())
                .saturating_sub(1)
                .min(byte_to_char_idx.len().saturating_sub(1));
            let end_char = (byte_to_char_idx[last_byte] + 1).min(chars.len());
            match best_match {
                Some((cur_start, _)) if start_char >= cur_start => {}
                _ => best_match = Some((start_char, end_char)),
            }
        }
    }

    if let Some((match_start, match_end)) = best_match {
        let win_start = match_start.saturating_sub(radius);
        let win_end = match_end.saturating_add(radius).min(chars.len());
        let mut out = String::new();
        if win_start > 0 {
            out.push('…');
        }
        out.extend(&chars[win_start..win_end]);
        if win_end < chars.len() {
            out.push('…');
        }
        return out;
    }

    let max_len = radius.saturating_mul(2);
    if chars.len() <= max_len {
        collapsed
    } else {
        let mut out: String = chars[..max_len].iter().collect();
        out.push('…');
        out
    }
}

/// Evaluates whether a history record matches all whitespace-separated query keywords,
/// returning a deterministic relevance score and highlighted context snippet.
///
/// When `include_ocr_text` is `false` (Free tier), only `title` and `file_path` are searched.
/// When `include_ocr_text` is `true` (Pro / Trial), `ocr_full_text` and `ocr_preview` are also
/// matched and prioritized for snippet extraction.
pub fn match_history_item(
    title: &str,
    ocr_preview: &str,
    ocr_full_text: &str,
    file_path: &str,
    query: &str,
    include_ocr_text: bool,
) -> Option<(u32, String)> {
    let trimmed_query = query.trim();
    if trimmed_query.is_empty() {
        return Some((1, ocr_preview.trim().to_string()));
    }

    let terms: Vec<String> = trimmed_query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|t| !t.is_empty())
        .collect();
    if terms.is_empty() {
        return Some((1, ocr_preview.trim().to_string()));
    }

    let title_l = title.to_lowercase();
    // Only the file name is searchable: matching the full absolute path would make words such as
    // "users", "pictures" or the storage folder name hit every single history item.
    let file_name = file_path.rsplit(['/', '\\']).next().unwrap_or(file_path);
    let path_l = file_name.to_lowercase();
    let ocr_preview_l = if include_ocr_text {
        ocr_preview.to_lowercase()
    } else {
        String::new()
    };
    let ocr_full_l = if include_ocr_text {
        ocr_full_text.to_lowercase()
    } else {
        String::new()
    };

    let mut score: u32 = 0;
    let mut ocr_full_hit = false;
    let mut ocr_preview_hit = false;
    let mut title_hit = false;

    for term in &terms {
        let in_title = title_l.contains(term.as_str());
        let in_path = path_l.contains(term.as_str());
        let in_ocr_full = include_ocr_text && ocr_full_l.contains(term.as_str());
        let in_ocr_preview = include_ocr_text && ocr_preview_l.contains(term.as_str());

        if !(in_title || in_path || in_ocr_full || in_ocr_preview) {
            return None;
        }

        if in_ocr_full || in_ocr_preview {
            score = score.saturating_add(30);
            if in_ocr_full {
                ocr_full_hit = true;
            }
            if in_ocr_preview {
                ocr_preview_hit = true;
            }
        }
        if in_title {
            score = score.saturating_add(20);
            title_hit = true;
        }
        if in_path {
            score = score.saturating_add(5);
        }
    }

    const DEFAULT_SNIPPET_RADIUS: usize = 36;
    let snippet = if include_ocr_text && ocr_full_hit && !ocr_full_text.trim().is_empty() {
        extract_search_snippet(ocr_full_text, &terms, DEFAULT_SNIPPET_RADIUS)
    } else if include_ocr_text && ocr_preview_hit && !ocr_preview.trim().is_empty() {
        extract_search_snippet(ocr_preview, &terms, DEFAULT_SNIPPET_RADIUS)
    } else if title_hit && !title.trim().is_empty() {
        extract_search_snippet(title, &terms, DEFAULT_SNIPPET_RADIUS)
    } else if include_ocr_text && !ocr_full_text.trim().is_empty() {
        extract_search_snippet(ocr_full_text, &terms, DEFAULT_SNIPPET_RADIUS)
    } else if include_ocr_text && !ocr_preview.trim().is_empty() {
        extract_search_snippet(ocr_preview, &terms, DEFAULT_SNIPPET_RADIUS)
    } else if !title.trim().is_empty() {
        extract_search_snippet(title, &terms, DEFAULT_SNIPPET_RADIUS)
    } else {
        extract_search_snippet(file_name, &terms, DEFAULT_SNIPPET_RADIUS)
    };

    Some((score, snippet))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cjk_full_text_search_and_multi_keyword_and_matching() {
        let full_text = "2026年第四季度财务报销审批流程：\n第一步打开电子发票校验页，核对税号与金额，\n第二步提交至部门主管审批。";
        let (score, snippet) = match_history_item(
            "截图 2026-12-08",
            "财务报销审批",
            full_text,
            "C:/Users/demo/Downloads/PinShot/shot_01.png",
            "发票 主管",
            true,
        )
        .expect("both CJK keywords should match full OCR text");

        assert_eq!(score, 60);
        assert!(snippet.contains("电子发票"));

        // Missing keyword must reject the item under AND semantics
        assert!(match_history_item(
            "截图 2026-12-08",
            "财务报销审批",
            full_text,
            "C:/Users/demo/Downloads/PinShot/shot_01.png",
            "发票 不存在的词",
            true,
        )
        .is_none());
    }

    #[test]
    fn free_tier_disables_ocr_fields_but_allows_title_and_path() {
        let full_text = "订单号 ORD-20261208-998877 客户签收完成";
        assert!(match_history_item(
            "桌面截图",
            "订单号 ORD-20261208-998877",
            full_text,
            "/tmp/shot_02.png",
            "ORD-20261208",
            false,
        )
        .is_none());

        let (title_score, title_snippet) = match_history_item(
            "发票核验截图",
            "含敏感OCR文字",
            full_text,
            "/tmp/invoice_2026.png",
            "发票 invoice",
            false,
        )
        .expect("title + path match should work on Free tier");
        assert_eq!(title_score, 25);
        assert_eq!(title_snippet, "发票核验截图");
    }

    #[test]
    fn snippet_extraction_handles_unicode_cjk_emoji_and_case_folding_safely() {
        // Includes CJK, 4-byte emoji, and Turkish dotted capital I ('İ' expands on to_lowercase)
        let tricky =
            "前缀一二三四五六七八九十🚀İstanbul核心关键词TARGET在这里结尾一二三四五六七八九十";
        let terms = vec!["target".to_string()];
        let snippet = extract_search_snippet(tricky, &terms, 6);
        assert!(snippet.starts_with('…'));
        assert!(snippet.ends_with('…'));
        assert!(snippet.contains("TARGET"));

        // Empty query returns trimmed preview with baseline score 1
        let empty = match_history_item("标题", "  预览文本  ", "全文", "a.png", "   ", true)
            .expect("empty query");
        assert_eq!(empty, (1, "预览文本".to_string()));

        // No match falls back to first 2 * radius_chars characters with ellipsis
        let fallback =
            extract_search_snippet("一二三四五六七八九十甲乙丙丁", &["zzz".to_string()], 4);
        assert_eq!(fallback, "一二三四五六七八…");
    }

    #[test]
    fn directory_names_in_the_storage_path_do_not_match_every_item() {
        assert!(match_history_item(
            "普通截图",
            "",
            "",
            "C:\\Users\\demo\\Pictures\\PinShot\\shot_01.png",
            "pictures",
            false,
        )
        .is_none());
        assert!(match_history_item(
            "普通截图",
            "",
            "",
            "/home/demo/Pictures/PinShot/shot_01.png",
            "shot_01",
            false,
        )
        .is_some());
    }

    #[test]
    fn scoring_ranks_ocr_hit_above_path_only() {
        let (ocr_hit, _) = match_history_item(
            "错误日志排查",
            "502 Bad Gateway",
            "upstream nginx 502 Bad Gateway timeout",
            "/shots/log.png",
            "502",
            true,
        )
        .expect("ocr hit");
        let (path_only, _) =
            match_history_item("普通截图", "", "", "/shots/error_502.png", "502", true)
                .expect("path hit");

        assert!(ocr_hit > path_only);
        assert_eq!(ocr_hit, 30);
        assert_eq!(path_only, 5);
    }
}
