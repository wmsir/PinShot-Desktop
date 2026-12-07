use chrono::{DateTime, Local, Utc};

use crate::types::FILENAME_TEMPLATE_DEFAULT;

const MAX_FILENAME_CHARS: usize = 96;

/// Expands a user-configurable export filename template with date/time/type/sequence tokens
/// and sanitizes illegal Windows/macOS/Linux filesystem characters.
///
/// Supported tokens:
/// `{type}`, `{yyyyMMdd}`, `{HHmmss}`, `{yyyy}`, `{MM}`, `{dd}`, `{HH}`, `{mm}`, `{ss}`, `{seq}`
///
/// When `now_ms` is `Some`, UTC formatting is used for deterministic cross-timezone behavior;
/// when `None`, the local wall-clock time is used.
pub fn format_export_file_name(
    template: &str,
    type_tag: &str,
    now_ms: Option<i64>,
    seq: Option<u32>,
) -> String {
    let (year, month, day, hour, minute, second) = match now_ms {
        Some(ms) => {
            let dt = DateTime::<Utc>::from_timestamp_millis(ms).unwrap_or_else(Utc::now);
            (
                dt.format("%Y").to_string(),
                dt.format("%m").to_string(),
                dt.format("%d").to_string(),
                dt.format("%H").to_string(),
                dt.format("%M").to_string(),
                dt.format("%S").to_string(),
            )
        }
        None => {
            let dt = Local::now();
            (
                dt.format("%Y").to_string(),
                dt.format("%m").to_string(),
                dt.format("%d").to_string(),
                dt.format("%H").to_string(),
                dt.format("%M").to_string(),
                dt.format("%S").to_string(),
            )
        }
    };

    let ymd = format!("{year}{month}{day}");
    let hms = format!("{hour}{minute}{second}");
    let clean_type = sanitize_filename_segment(type_tag);
    let effective_type = if clean_type.is_empty() {
        "Shot".to_string()
    } else {
        clean_type
    };
    let seq_str = format!("{:03}", seq.unwrap_or(1));

    let raw_template = if template.trim().is_empty() {
        FILENAME_TEMPLATE_DEFAULT
    } else {
        template.trim()
    };

    let expanded = raw_template
        .replace("{type}", &effective_type)
        .replace("{yyyyMMdd}", &ymd)
        .replace("{HHmmss}", &hms)
        .replace("{yyyy}", &year)
        .replace("{MM}", &month)
        .replace("{dd}", &day)
        .replace("{HH}", &hour)
        .replace("{mm}", &minute)
        .replace("{ss}", &second)
        .replace("{seq}", &seq_str);

    let sanitized = sanitize_filename_segment(&expanded);
    if sanitized.is_empty() {
        return format!("PinShot_{effective_type}_{ymd}_{hms}");
    }
    sanitized
}

pub fn sanitize_filename_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_FILENAME_CHARS));
    let mut prev_space = false;

    for ch in raw.chars() {
        let forbidden = matches!(
            ch,
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0'
        ) || ch.is_control();

        if forbidden {
            if !prev_space && !out.is_empty() {
                out.push('_');
                prev_space = true;
            }
            continue;
        }

        if ch.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push('_');
                prev_space = true;
            }
            continue;
        }

        out.push(ch);
        prev_space = ch == '_';
    }

    let trimmed = out
        .trim_matches(|c: char| c == '.' || c == '_' || c == ' ')
        .to_string();

    if trimmed.chars().count() <= MAX_FILENAME_CHARS {
        trimmed
    } else {
        trimmed.chars().take(MAX_FILENAME_CHARS).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_all_tokens_deterministically() {
        // 2026-12-07 09:05:03 UTC
        let ts_ms = DateTime::parse_from_rfc3339("2026-12-07T09:05:03Z")
            .unwrap()
            .timestamp_millis();
        let name = format_export_file_name(
            "PinShot_{type}_{yyyyMMdd}_{HHmmss}_{seq}",
            "Capture",
            Some(ts_ms),
            Some(7),
        );
        assert_eq!(name, "PinShot_Capture_20261207_090503_007");
    }

    #[test]
    fn sanitizes_illegal_chars_and_handles_empty_template() {
        let ts_ms = DateTime::parse_from_rfc3339("2026-06-01T14:22:33Z")
            .unwrap()
            .timestamp_millis();
        let name = format_export_file_name(
            "  ../My:Shot*<?>|\"Name  _{yyyy}-{MM}-{dd} ",
            "Pin",
            Some(ts_ms),
            None,
        );
        assert!(!name.contains(':'));
        assert!(!name.contains('*'));
        assert!(!name.contains('/'));
        assert!(!name.contains('\\'));
        assert!(name.ends_with("2026-06-01"));

        let fallback = format_export_file_name("   ///:::   ", "Ocr", Some(ts_ms), None);
        assert_eq!(fallback, "PinShot_Ocr_20260601_142233");
    }

    #[test]
    fn caps_overlong_filenames_to_96_chars() {
        let long_tpl = "A".repeat(160);
        let name = format_export_file_name(&long_tpl, "Shot", Some(1_700_000_000_000), None);
        assert_eq!(name.chars().count(), MAX_FILENAME_CHARS);
    }
}
