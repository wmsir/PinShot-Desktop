use crate::types::OcrTextBlock;

fn is_cjk_char(ch: char) -> bool {
    let cp = ch as u32;
    (0x4E00..=0x9FFF).contains(&cp)
        || (0x3400..=0x4DBF).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0x3040..=0x30FF).contains(&cp) // Hiragana / Katakana
        || (0xAC00..=0xD7AF).contains(&cp) // Hangul
}

fn is_cjk_punct(ch: char) -> bool {
    matches!(
        ch,
        '，' | '。'
            | '、'
            | '；'
            | '：'
            | '？'
            | '！'
            | '（'
            | '）'
            | '【'
            | '】'
            | '《'
            | '》'
            | '「'
            | '」'
            | '『'
            | '』'
            | '“'
            | '”'
            | '‘'
            | '’'
            | '—'
            | '…'
            | '·'
            | '￥'
    )
}

/// Cleans spurious single ASCII spaces inserted by legacy OCR engines (notably `Windows.Media.Ocr`)
/// between adjacent CJK characters or between CJK characters and full-width punctuation, while
/// strictly preserving English word spaces, numbers, symbols, and leading/column code indentation.
pub fn clean_cjk_ocr_spaces(raw: &str) -> String {
    if !raw.contains(' ') {
        return raw.to_string();
    }

    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let len = chars.len();
    let mut i = 0usize;

    while i < len {
        let ch = chars[i];
        if ch == ' ' {
            // Preserve leading indentation and multi-space column separators verbatim.
            let prev_is_space = i == 0 || chars[i - 1] == ' ' || chars[i - 1] == '\t';
            let next_is_space = i + 1 >= len || chars[i + 1] == ' ' || chars[i + 1] == '\t';
            if prev_is_space || next_is_space {
                out.push(' ');
                i += 1;
                continue;
            }
            let prev = chars[i - 1];
            let next = chars[i + 1];
            let drop_space = (is_cjk_char(prev) && is_cjk_char(next))
                || (is_cjk_char(prev) && is_cjk_punct(next))
                || (is_cjk_punct(prev) && is_cjk_char(next))
                || (is_cjk_punct(prev) && is_cjk_punct(next));
            if !drop_space {
                out.push(' ');
            }
        } else {
            out.push(ch);
        }
        i += 1;
    }

    out
}

/// Scores an OCR recognition candidate (used when comparing original vs. dark-mode/contrast-enhanced
/// passes on native engines) by readable character yield, script sanity, and confidence.
pub fn score_ocr_blocks_quality(blocks: &[OcrTextBlock]) -> f64 {
    if blocks.is_empty() {
        return 0.0;
    }
    let mut score = 0.0f64;
    for blk in blocks {
        let trimmed = blk.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let conf = f64::from(blk.confidence.clamp(0.1, 1.0));
        let mut meaningful = 0.0f64;
        let mut noise = 0.0f64;
        for ch in trimmed.chars() {
            if ch.is_whitespace() {
                continue;
            }
            if is_cjk_char(ch) {
                meaningful += 1.6;
            } else if ch.is_ascii_alphanumeric() {
                meaningful += 1.0;
            } else if is_cjk_punct(ch)
                || matches!(
                    ch,
                    '.' | ',' | ':' | ';' | '-' | '_' | '/' | '(' | ')' | '[' | ']' | '{' | '}'
                        | '"' | '\'' | '=' | '+' | '%' | '¥' | '$' | '@' | '#'
                )
            {
                meaningful += 0.45;
            } else {
                noise += 0.6;
            }
        }
        let net = (meaningful - noise * 0.5).max(0.0);
        score += net * conf;
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::RectArea;

    #[test]
    fn clean_cjk_ocr_spaces_removes_winrt_cjk_gaps_and_preserves_code_and_english() {
        assert_eq!(
            clean_cjk_ocr_spaces("授 权 编 号 ： LIC-2026-842AFA91 · 有 效 期 至 2027-12-11"),
            "授权编号： LIC-2026-842AFA91 · 有效期至 2027-12-11"
        );
        assert_eq!(
            clean_cjk_ocr_spaces("你 好 ， 世 界 ！ Hello World 123"),
            "你好，世界！ Hello World 123"
        );
        // Preserve leading indentation and multi-space column gaps
        assert_eq!(
            clean_cjk_ocr_spaces("    \"productCode\": \"18070001\""),
            "    \"productCode\": \"18070001\""
        );
        assert_eq!(
            clean_cjk_ocr_spaces("姓 名    手 机 号"),
            "姓名    手机号"
        );
    }

    #[test]
    fn score_ocr_blocks_prefers_richer_cleaner_recognition() {
        let sparse = vec![OcrTextBlock {
            id: "0".to_string(),
            text: "|| ~".to_string(),
            bounds: RectArea::default(),
            confidence: 0.5,
        }];
        let rich = vec![OcrTextBlock {
            id: "0".to_string(),
            text: "瞬贴 PinShot 离线识字测试 2026".to_string(),
            bounds: RectArea::default(),
            confidence: 0.96,
        }];
        assert!(score_ocr_blocks_quality(&rich) > score_ocr_blocks_quality(&sparse) * 5.0);
    }
}
