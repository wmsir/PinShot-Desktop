//! Offline AI bilingual subtitle engine, SRT/VTT/ASS/SSA/LRC parser & exporter,
//! Whisper streaming chunk merger, offline English-Chinese dictionary + lemmatizer,
//! and intensive listening vocabulary book (Anki TSV / Markdown export).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SubtitleStyleMeta {
    pub name: String,
    pub font_name: String,
    pub font_size: u32,
    pub primary_color: String,
    pub outline_color: String,
    pub alignment: u8,
    pub margin_v: i32,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BilingualSubtitleCue {
    pub id: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub primary_text: String,
    pub secondary_text: String,
    pub style_name: String,
    pub alignment: u8,
    pub speaker: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ParsedSubtitleDocument {
    pub format: String,
    pub styles: Vec<SubtitleStyleMeta>,
    pub cues: Vec<BilingualSubtitleCue>,
    pub referenced_fonts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WordLookupResult {
    pub query: String,
    pub lemma: String,
    pub phonetic: String,
    pub pos: String,
    pub meaning_zh: String,
    pub example_en: String,
    pub source: String,
    pub found: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VocabCardItem {
    pub id: String,
    pub word: String,
    pub lemma: String,
    pub phonetic: String,
    pub pos: String,
    pub meaning_zh: String,
    pub context_sentence: String,
    pub context_translation: String,
    pub media_title: String,
    pub media_path: String,
    pub timestamp_ms: u64,
    pub created_at: u64,
    pub review_count: u32,
    pub mastered: bool,
}

fn parse_hms_timestamp_ms(raw: &str) -> Option<u64> {
    let trimmed = raw.trim().replace(',', ".");
    let parts: Vec<&str> = trimmed.split(':').collect();
    let (h, m, sec_part) = match parts.len() {
        3 => (
            parts[0].trim().parse::<u64>().ok()?,
            parts[1].trim().parse::<u64>().ok()?,
            parts[2].trim(),
        ),
        2 => (0u64, parts[0].trim().parse::<u64>().ok()?, parts[1].trim()),
        _ => return None,
    };
    let mut sec_iter = sec_part.split('.');
    let s = sec_iter.next()?.trim().parse::<u64>().ok()?;
    let frac = sec_iter.next().unwrap_or("0").trim();
    if !frac.is_ascii() {
        return None;
    }
    let ms = match frac.len() {
        0 => 0u64,
        1 => frac.parse::<u64>().ok()? * 100,
        2 => frac.parse::<u64>().ok()? * 10,
        _ => frac[..3].parse::<u64>().ok()?,
    };
    Some(((h * 60 + m) * 60 + s) * 1000 + ms)
}

fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn strip_ass_override_tags(raw: &str) -> (String, Option<u8>, Option<String>) {
    let mut out = String::with_capacity(raw.len());
    let mut alignment: Option<u8> = None;
    let mut font_override: Option<String> = None;
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if let Some(close_rel) = raw[i + 1..].find('}') {
                let tag_body = &raw[i + 1..i + 1 + close_rel];
                if let Some(an_pos) = tag_body.find("\\an") {
                    let digit = tag_body[an_pos + 3..].chars().next();
                    if let Some(d) = digit.and_then(|c| c.to_digit(10)) {
                        if (1..=9).contains(&d) {
                            alignment = Some(d as u8);
                        }
                    }
                }
                if let Some(fn_pos) = tag_body.find("\\fn") {
                    let rest = &tag_body[fn_pos + 3..];
                    let end = rest.find('\\').unwrap_or(rest.len());
                    let name = rest[..end].trim();
                    if !name.is_empty() {
                        font_override = Some(name.to_string());
                    }
                }
                i += close_rel + 2;
                continue;
            }
        }
        let ch = raw[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    let normalized = out
        .replace("\\N", "\n")
        .replace("\\n", "\n")
        .replace("\\h", " ");
    (normalized, alignment, font_override)
}

fn is_cjk_heavy(text: &str) -> bool {
    let mut cjk = 0usize;
    let mut latin = 0usize;
    for ch in text.chars() {
        if ('\u{4E00}'..='\u{9FFF}').contains(&ch)
            || ('\u{3040}'..='\u{30FF}').contains(&ch)
            || ('\u{AC00}'..='\u{D7AF}').contains(&ch)
        {
            cjk += 1;
        } else if ch.is_ascii_alphabetic() {
            latin += 1;
        }
    }
    cjk > 0 && cjk * 2 >= latin
}

fn split_bilingual_lines(lines: &[String]) -> (String, String) {
    let clean: Vec<String> = lines
        .iter()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if clean.is_empty() {
        return (String::new(), String::new());
    }
    if clean.len() == 1 {
        return (clean[0].clone(), String::new());
    }
    // If line 0 and line 1 differ in script (e.g. English + Chinese), split into primary & secondary
    let first_cjk = is_cjk_heavy(&clean[0]);
    let second_cjk = is_cjk_heavy(&clean[1]);
    if first_cjk != second_cjk {
        if !first_cjk {
            // English primary, Chinese secondary
            return (clean[0].clone(), clean[1..].join(" "));
        }
        // Chinese top, English bottom -> keep foreign language as primary for study lookup
        return (clean[1..].join(" "), clean[0].clone());
    }
    (clean.join("\n"), String::new())
}

fn ass_color_to_css_hex(ass_color: &str) -> String {
    // ASS color format: &HAABBGGRR or &HBBGGRR
    let cleaned = ass_color
        .trim()
        .trim_start_matches("&H")
        .trim_start_matches("&h")
        .trim_end_matches('&');
    if !cleaned.bytes().all(|b| b.is_ascii_hexdigit()) || cleaned.len() < 6 {
        return "#FFFFFF".to_string();
    }
    let hex = &cleaned[cleaned.len() - 6..];
    let bb = &hex[0..2];
    let gg = &hex[2..4];
    let rr = &hex[4..6];
    format!("#{rr}{gg}{bb}")
}

/// Parses `.srt`, `.vtt`, `.ass`, `.ssa`, or `.lrc` subtitle files into normalized bilingual cues
/// while preserving ASS styles and external font declarations.
pub fn parse_subtitle_text(raw: &str, hint_ext: &str) -> ParsedSubtitleDocument {
    let cleaned = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let ext = hint_ext.trim().trim_start_matches('.').to_ascii_lowercase();

    if ext == "ass" || ext == "ssa" || cleaned.contains("[Script Info]") || cleaned.contains("[Events]") {
        return parse_ass_ssa(&cleaned);
    }
    if ext == "lrc" || (!cleaned.contains("-->") && cleaned.lines().any(|l| l.trim_start().starts_with('[') && l.contains(':'))) {
        return parse_lrc(&cleaned);
    }
    parse_srt_or_vtt(&cleaned, if ext == "vtt" || cleaned.trim_start().starts_with("WEBVTT") { "vtt" } else { "srt" })
}

fn parse_srt_or_vtt(cleaned: &str, format: &str) -> ParsedSubtitleDocument {
    let mut cues = Vec::new();
    let mut idx = 0usize;

    for block in cleaned.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if lines.is_empty() {
            continue;
        }
        let Some(time_line_pos) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let time_line = lines[time_line_pos];
        let Some((left, right_raw)) = time_line.split_once("-->") else {
            continue;
        };
        let right = right_raw.split_whitespace().next().unwrap_or(right_raw);
        let (Some(start_ms), Some(end_ms)) = (
            parse_hms_timestamp_ms(left),
            parse_hms_timestamp_ms(right),
        ) else {
            continue;
        };
        if end_ms <= start_ms {
            continue;
        }
        let text_lines: Vec<String> = lines[(time_line_pos + 1)..]
            .iter()
            .map(|l| strip_html_tags(l).trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if text_lines.is_empty() {
            continue;
        }
        let (primary_text, secondary_text) = split_bilingual_lines(&text_lines);
        idx += 1;
        cues.push(BilingualSubtitleCue {
            id: format!("cue_{idx}"),
            start_ms,
            end_ms,
            primary_text,
            secondary_text,
            style_name: "Default".to_string(),
            alignment: 2,
            speaker: String::new(),
        });
    }

    cues.sort_by_key(|c| (c.start_ms, c.end_ms));
    ParsedSubtitleDocument {
        format: format.to_string(),
        styles: Vec::new(),
        cues,
        referenced_fonts: Vec::new(),
    }
}

fn parse_ass_ssa(cleaned: &str) -> ParsedSubtitleDocument {
    let mut styles = Vec::new();
    let mut cues = Vec::new();
    let mut fonts = Vec::new();
    let mut section = String::new();
    let mut style_fields: Vec<String> = Vec::new();
    let mut event_fields: Vec<String> = Vec::new();
    let mut idx = 0usize;

    for raw_line in cleaned.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line.to_ascii_lowercase();
            continue;
        }
        if section.contains("styles") {
            if let Some(fmt) = line.strip_prefix("Format:") {
                style_fields = fmt.split(',').map(|s| s.trim().to_ascii_lowercase()).collect();
            } else if let Some(body) = line.strip_prefix("Style:") {
                let vals: Vec<&str> = body.split(',').map(str::trim).collect();
                let get = |key: &str| -> &str {
                    style_fields
                        .iter()
                        .position(|k| k == key)
                        .and_then(|p| vals.get(p))
                        .copied()
                        .unwrap_or("")
                };
                let font_name = get("fontname").to_string();
                if !font_name.is_empty() && !fonts.contains(&font_name) {
                    fonts.push(font_name.clone());
                }
                styles.push(SubtitleStyleMeta {
                    name: get("name").to_string(),
                    font_name,
                    font_size: get("fontsize").parse::<u32>().unwrap_or(24),
                    primary_color: ass_color_to_css_hex(get("primarycolour")),
                    outline_color: ass_color_to_css_hex(get("outlinecolour")),
                    alignment: get("alignment").parse::<u8>().unwrap_or(2).clamp(1, 9),
                    margin_v: get("marginv").parse::<i32>().unwrap_or(24),
                    bold: get("bold") == "-1" || get("bold") == "1",
                    italic: get("italic") == "-1" || get("italic") == "1",
                });
            }
        } else if section == "[events]" {
            if let Some(fmt) = line.strip_prefix("Format:") {
                event_fields = fmt.split(',').map(|s| s.trim().to_ascii_lowercase()).collect();
            } else if let Some(body) = line.strip_prefix("Dialogue:") {
                let field_count = if event_fields.is_empty() { 10 } else { event_fields.len() };
                let parts: Vec<&str> = body.splitn(field_count, ',').collect();
                let get = |key: &str, fallback_idx: usize| -> &str {
                    let pos = event_fields
                        .iter()
                        .position(|k| k == key)
                        .unwrap_or(fallback_idx);
                    parts.get(pos).map(|s| s.trim()).unwrap_or("")
                };
                let (Some(start_ms), Some(end_ms)) = (
                    parse_hms_timestamp_ms(get("start", 1)),
                    parse_hms_timestamp_ms(get("end", 2)),
                ) else {
                    continue;
                };
                if end_ms <= start_ms {
                    continue;
                }
                let style_name = get("style", 3).to_string();
                let speaker = get("name", 4).to_string();
                let raw_text = get("text", field_count.saturating_sub(1));
                let (clean_text, an_override, font_override) = strip_ass_override_tags(raw_text);
                if let Some(f) = font_override {
                    if !fonts.contains(&f) {
                        fonts.push(f);
                    }
                }
                let lines: Vec<String> = clean_text
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect();
                if lines.is_empty() {
                    continue;
                }
                let (primary_text, secondary_text) = split_bilingual_lines(&lines);
                let style_align = styles
                    .iter()
                    .find(|s| s.name == style_name)
                    .map(|s| s.alignment)
                    .unwrap_or(2);
                idx += 1;
                cues.push(BilingualSubtitleCue {
                    id: format!("ass_{idx}"),
                    start_ms,
                    end_ms,
                    primary_text,
                    secondary_text,
                    style_name,
                    alignment: an_override.unwrap_or(style_align),
                    speaker,
                });
            }
        }
    }

    cues.sort_by_key(|c| (c.start_ms, c.end_ms));
    ParsedSubtitleDocument {
        format: "ass".to_string(),
        styles,
        cues,
        referenced_fonts: fonts,
    }
}

fn parse_lrc(cleaned: &str) -> ParsedSubtitleDocument {
    let mut stamped: Vec<(u64, String)> = Vec::new();
    for line in cleaned.lines() {
        let mut rest = line.trim();
        let mut line_times = Vec::new();
        while rest.starts_with('[') {
            let Some(close) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..close];
            if let Some(ms) = parse_hms_timestamp_ms(tag) {
                line_times.push(ms);
            }
            rest = rest[close + 1..].trim_start();
        }
        let text = rest.trim();
        if !text.is_empty() {
            for t in line_times {
                stamped.push((t, text.to_string()));
            }
        }
    }
    stamped.sort_by_key(|(t, _)| *t);

    // Group identical timestamps into bilingual lyric cues
    let mut cues: Vec<BilingualSubtitleCue> = Vec::new();
    for (t, text) in stamped {
        if let Some(last) = cues.last_mut() {
            if last.start_ms == t && last.secondary_text.is_empty() {
                last.secondary_text = text;
                continue;
            }
        }
        let id = format!("lrc_{}", cues.len() + 1);
        cues.push(BilingualSubtitleCue {
            id,
            start_ms: t,
            end_ms: t + 4000,
            primary_text: text,
            secondary_text: String::new(),
            style_name: "Lyrics".to_string(),
            alignment: 2,
            speaker: String::new(),
        });
    }
    for i in 0..cues.len() {
        if i + 1 < cues.len() {
            cues[i].end_ms = cues[i + 1].start_ms.max(cues[i].start_ms + 300);
        }
    }

    ParsedSubtitleDocument {
        format: "lrc".to_string(),
        styles: Vec::new(),
        cues,
        referenced_fonts: Vec::new(),
    }
}

/// Merges a secondary/translated cue list into primary cues by maximum time overlap.
pub fn merge_bilingual_cues(
    primary: &[BilingualSubtitleCue],
    secondary: &[BilingualSubtitleCue],
) -> Vec<BilingualSubtitleCue> {
    primary
        .iter()
        .map(|p| {
            let mut out = p.clone();
            if !out.secondary_text.is_empty() {
                return out;
            }
            let mut best_overlap = 0u64;
            let mut best_text = String::new();
            for s in secondary {
                let ov_start = p.start_ms.max(s.start_ms);
                let ov_end = p.end_ms.min(s.end_ms);
                if ov_end > ov_start {
                    let ov = ov_end - ov_start;
                    if ov > best_overlap {
                        best_overlap = ov;
                        best_text = s.primary_text.clone();
                    }
                }
            }
            if !best_text.is_empty() {
                out.secondary_text = best_text;
            }
            out
        })
        .collect()
}

/// Merges streaming Whisper chunk outputs (offset by `chunk_offset_ms`) into the accumulated cue
/// timeline, deduplicating overlap boundary repeats smoothly.
pub fn merge_whisper_chunk_cues(
    existing: &[BilingualSubtitleCue],
    incoming_chunk: &[BilingualSubtitleCue],
    chunk_offset_ms: u64,
) -> Vec<BilingualSubtitleCue> {
    let mut out = existing.to_vec();
    for c in incoming_chunk {
        let text = c.primary_text.trim();
        if text.is_empty() {
            continue;
        }
        let start_ms = c.start_ms.saturating_add(chunk_offset_ms);
        let end_ms = c.end_ms.saturating_add(chunk_offset_ms).max(start_ms + 250);
        let is_dup = out.iter().rev().take(4).any(|prev| {
            let time_close = prev.start_ms.abs_diff(start_ms) <= 1200;
            time_close && prev.primary_text.trim().eq_ignore_ascii_case(text)
        });
        if is_dup {
            continue;
        }
        out.push(BilingualSubtitleCue {
            id: format!("wh_{}_{}", start_ms, out.len() + 1),
            start_ms,
            end_ms,
            primary_text: text.to_string(),
            secondary_text: c.secondary_text.trim().to_string(),
            style_name: "Whisper".to_string(),
            alignment: 2,
            speaker: c.speaker.clone(),
        });
    }
    out.sort_by_key(|c| (c.start_ms, c.end_ms));
    out
}

fn format_srt_ms(ms: u64) -> String {
    let total_sec = ms / 1000;
    let rem_ms = ms % 1000;
    let h = total_sec / 3600;
    let m = (total_sec % 3600) / 60;
    let s = total_sec % 60;
    format!("{h:02}:{m:02}:{s:02},{rem_ms:03}")
}

fn format_ass_ms(ms: u64) -> String {
    let total_cs = ms / 10;
    let cs = total_cs % 100;
    let total_sec = total_cs / 100;
    let h = total_sec / 3600;
    let m = (total_sec % 3600) / 60;
    let s = total_sec % 60;
    format!("{h}:{m:02}:{s:02}.{cs:02}")
}

pub fn export_bilingual_srt(cues: &[BilingualSubtitleCue]) -> String {
    let mut out = String::new();
    for (idx, c) in cues.iter().enumerate() {
        let p = c.primary_text.trim();
        let s = c.secondary_text.trim();
        if p.is_empty() && s.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "{}\n{} --> {}\n",
            idx + 1,
            format_srt_ms(c.start_ms),
            format_srt_ms(c.end_ms.max(c.start_ms + 200))
        ));
        if !p.is_empty() {
            out.push_str(p);
            out.push('\n');
        }
        if !s.is_empty() {
            out.push_str(s);
            out.push('\n');
        }
        out.push('\n');
    }
    out
}

pub fn export_bilingual_ass(cues: &[BilingualSubtitleCue], font_name: &str) -> String {
    let safe_font = if font_name.trim().is_empty() {
        "Noto Sans SC"
    } else {
        font_name.trim()
    };
    let mut out = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 1920\nPlayResY: 1080\nWrapStyle: 0\n\n\
         [V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Primary,{safe_font},54,&H00FFFFFF,&H0000FFFF,&H00121826,&H80000000,-1,0,0,0,100,100,0,0,1,2.5,1,2,40,40,36,1\n\
         Style: Secondary,{safe_font},42,&H0080E5FF,&H0000FFFF,&H00121826,&H80000000,0,0,0,0,100,100,0,0,1,2,1,2,40,40,94,1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
    );
    for c in cues {
        let start = format_ass_ms(c.start_ms);
        let end = format_ass_ms(c.end_ms.max(c.start_ms + 200));
        if !c.primary_text.trim().is_empty() {
            let txt = c.primary_text.trim().replace('\n', "\\N");
            out.push_str(&format!("Dialogue: 0,{start},{end},Primary,,0,0,0,,{txt}\n"));
        }
        if !c.secondary_text.trim().is_empty() {
            let txt = c.secondary_text.trim().replace('\n', "\\N");
            out.push_str(&format!("Dialogue: 0,{start},{end},Secondary,,0,0,0,,{txt}\n"));
        }
    }
    out
}

fn format_lrc_ms(ms: u64) -> String {
    let total_cs = ms / 10;
    let cs = total_cs % 100;
    let total_sec = total_cs / 100;
    let m = total_sec / 60;
    let s = total_sec % 60;
    format!("[{m:02}:{s:02}.{cs:02}]")
}

/// Exports synced bilingual lyrics/subtitles in standard `.lrc` format (sharing exact timestamps
/// for original + translation lines so music players render bilingual synced lyrics cleanly).
pub fn export_bilingual_lrc(cues: &[BilingualSubtitleCue]) -> String {
    let mut out = String::new();
    for c in cues {
        let p = c.primary_text.trim().replace(['\r', '\n'], " ");
        let s = c.secondary_text.trim().replace(['\r', '\n'], " ");
        if p.is_empty() && s.is_empty() {
            continue;
        }
        let ts = format_lrc_ms(c.start_ms);
        if !p.is_empty() {
            out.push_str(&ts);
            out.push_str(&p);
            out.push('\n');
        }
        if !s.is_empty() {
            out.push_str(&ts);
            out.push_str(&s);
            out.push('\n');
        }
    }
    out
}

/// Lemmatizes common English inflections & irregular verbs to base dictionary forms.
pub fn lemmatize_english_word(raw: &str) -> Vec<String> {
    let cleaned: String = raw
        .trim()
        .trim_matches(|c: char| !c.is_ascii_alphabetic() && c != '-' && c != '\'')
        .to_ascii_lowercase();
    if cleaned.is_empty() {
        return Vec::new();
    }
    let mut candidates = vec![cleaned.clone()];

    const IRREGULAR: &[(&str, &str)] = &[
        ("am", "be"), ("is", "be"), ("are", "be"), ("was", "be"), ("were", "be"), ("been", "be"),
        ("had", "have"), ("has", "have"), ("did", "do"), ("done", "do"), ("does", "do"),
        ("went", "go"), ("gone", "go"), ("came", "come"), ("saw", "see"), ("seen", "see"),
        ("made", "make"), ("took", "take"), ("taken", "take"), ("gave", "give"), ("given", "give"),
        ("got", "get"), ("gotten", "get"), ("found", "find"), ("thought", "think"),
        ("told", "tell"), ("became", "become"), ("left", "leave"), ("felt", "feel"),
        ("brought", "bring"), ("began", "begin"), ("begun", "begin"), ("kept", "keep"),
        ("held", "hold"), ("wrote", "write"), ("written", "write"), ("stood", "stand"),
        ("heard", "hear"), ("meant", "mean"), ("met", "meet"), ("ran", "run"),
        ("paid", "pay"), ("sat", "sit"), ("spoke", "speak"), ("spoken", "speak"),
        ("led", "lead"), ("grew", "grow"), ("grown", "grow"), ("lost", "lose"),
        ("fell", "fall"), ("fallen", "fall"), ("sent", "send"), ("built", "build"),
        ("understood", "understand"), ("drew", "draw"), ("drawn", "draw"),
        ("broke", "break"), ("broken", "break"), ("spent", "spend"), ("drove", "drive"),
        ("driven", "drive"), ("bought", "buy"), ("wore", "wear"), ("worn", "wear"),
        ("chose", "choose"), ("chosen", "choose"), ("caught", "catch"), ("taught", "teach"),
        ("knew", "know"), ("known", "know"), ("flew", "fly"), ("flown", "fly"),
        ("forgot", "forget"), ("forgotten", "forget"), ("hidden", "hide"), ("hid", "hide"),
        ("risen", "rise"), ("rose", "rise"), ("thrown", "throw"), ("threw", "throw"),
        ("better", "good"), ("best", "good"), ("worse", "bad"), ("worst", "bad"),
        ("children", "child"), ("people", "person"), ("men", "man"), ("women", "woman"),
        ("analyses", "analysis"), ("criteria", "criterion"), ("phenomena", "phenomenon"),
    ];

    for (inflected, base) in IRREGULAR {
        if cleaned == *inflected {
            candidates.push((*base).to_string());
        }
    }

    if let Some(stem) = cleaned.strip_suffix("ies") {
        if stem.len() >= 2 {
            candidates.push(format!("{stem}y"));
        }
    }
    if let Some(stem) = cleaned.strip_suffix("ied") {
        if stem.len() >= 2 {
            candidates.push(format!("{stem}y"));
        }
    }
    if let Some(stem) = cleaned.strip_suffix("ing") {
        if stem.len() >= 3 {
            candidates.push(stem.to_string());
            candidates.push(format!("{stem}e"));
            let b = stem.as_bytes();
            if stem.is_ascii() && b.len() >= 2 && b[b.len() - 1] == b[b.len() - 2] {
                candidates.push(stem[..stem.len() - 1].to_string());
            }
        }
    }
    if let Some(stem) = cleaned.strip_suffix("ed") {
        if stem.len() >= 2 {
            candidates.push(stem.to_string());
            candidates.push(format!("{stem}e"));
            let b = stem.as_bytes();
            if stem.is_ascii() && b.len() >= 2 && b[b.len() - 1] == b[b.len() - 2] {
                candidates.push(stem[..stem.len() - 1].to_string());
            }
        }
    }
    if let Some(stem) = cleaned.strip_suffix("es") {
        if stem.len() >= 2 {
            candidates.push(stem.to_string());
        }
    }
    if let Some(stem) = cleaned.strip_suffix('s') {
        if stem.len() >= 3 && !cleaned.ends_with("ss") {
            candidates.push(stem.to_string());
        }
    }
    if let Some(stem) = cleaned.strip_suffix("ly") {
        if stem.len() >= 3 {
            candidates.push(stem.to_string());
            if let Some(i_stem) = stem.strip_suffix('i') {
                candidates.push(format!("{i_stem}y"));
            }
        }
    }
    if let Some(stem) = cleaned.strip_suffix("er") {
        if stem.len() >= 3 {
            candidates.push(stem.to_string());
            candidates.push(format!("{stem}e"));
        }
    }
    if let Some(stem) = cleaned.strip_suffix("est") {
        if stem.len() >= 3 {
            candidates.push(stem.to_string());
            candidates.push(format!("{stem}e"));
        }
    }

    candidates
}

/// Embedded zero-latency offline English-Chinese core dictionary covering high-frequency academic,
/// tech/CS, workplace, cinema, and intensive listening vocabulary.
const OFFLINE_CORE_DICT: &[(&str, &str, &str, &str)] = &[
    ("abandon", "/əˈbændən/", "v.", "放弃；抛弃；中止"),
    ("abstract", "/ˈæbstrækt/", "adj./n.", "抽象的；摘要；提取"),
    ("accelerate", "/əkˈseləreɪt/", "v.", "加速；促进"),
    ("access", "/ˈækses/", "n./v.", "访问；入口；获取"),
    ("accomplish", "/əˈkʌmplɪʃ/", "v.", "完成；实现；达到"),
    ("accurate", "/ˈækjərət/", "adj.", "准确的；精确的"),
    ("achieve", "/əˈtʃiːv/", "v.", "实现；达成；获得"),
    ("acknowledge", "/əkˈnɒlɪdʒ/", "v.", "承认；致谢；确认收到"),
    ("acquire", "/əˈkwaɪər/", "v.", "获得；习得；收购"),
    ("adapt", "/əˈdæpt/", "v.", "适应；改编；调整"),
    ("adequate", "/ˈædɪkwət/", "adj.", "足够的；适当的"),
    ("adjust", "/əˈdʒʌst/", "v.", "调整；校准；适应"),
    ("advance", "/ədˈvɑːns/", "v./n.", "前进；推进；提前"),
    ("advantage", "/ədˈvɑːntɪdʒ/", "n.", "优势；有利条件"),
    ("advocate", "/ˈædvəkeɪt/", "v./n.", "提倡；拥护；倡导者"),
    ("affect", "/əˈfekt/", "v.", "影响；打动"),
    ("algorithm", "/ˈælɡərɪðəm/", "n.", "算法；运算规则"),
    ("align", "/əˈlaɪn/", "v.", "对齐；使一致；结盟"),
    ("allocate", "/ˈæləkeɪt/", "v.", "分配；划拨（内存/资源）"),
    ("alter", "/ˈɔːltər/", "v.", "改变；修改"),
    ("alternative", "/ɔːlˈtɜːrnətɪv/", "n./adj.", "替代方案；备选的"),
    ("ambiguous", "/æmˈbɪɡjuəs/", "adj.", "模棱两可的；有歧义的"),
    ("ambitious", "/æmˈbɪʃəs/", "adj.", "有雄心的；宏大的"),
    ("analyze", "/ˈænəlaɪz/", "v.", "分析；解析"),
    ("analysis", "/əˈnæləsɪs/", "n.", "分析；解析报告"),
    ("anomaly", "/əˈnɒməli/", "n.", "异常；反常现象"),
    ("anticipate", "/ænˈtɪsɪpeɪt/", "v.", "预期；预料；期待"),
    ("apparent", "/əˈpærənt/", "adj.", "明显的；表面上的"),
    ("appeal", "/əˈpiːl/", "v./n.", "呼吁；吸引；上诉"),
    ("apply", "/əˈplaɪ/", "v.", "应用；申请；适用"),
    ("approach", "/əˈprəʊtʃ/", "n./v.", "方法；途径；接近"),
    ("appropriate", "/əˈprəʊpriət/", "adj.", "恰当的；合适的"),
    ("approximate", "/əˈprɒksɪmət/", "adj./v.", "大约的；近似"),
    ("arbitrary", "/ˈɑːrbɪtrəri/", "adj.", "任意的；武断的"),
    ("architecture", "/ˈɑːrkɪtektʃər/", "n.", "架构；体系结构；建筑"),
    ("arise", "/əˈraɪz/", "v.", "出现；产生；引起"),
    ("artifact", "/ˈɑːrtɪfækt/", "n.", "制品；人工产物；画面伪影"),
    ("aspect", "/ˈæspekt/", "n.", "方面；层面；画幅比例"),
    ("assemble", "/əˈsembl/", "v.", "组装；集合；汇编"),
    ("assert", "/əˈsɜːrt/", "v.", "断言；主张；声明"),
    ("assess", "/əˈses/", "v.", "评估；评定"),
    ("assign", "/əˈsaɪn/", "v.", "分配；指派；赋值"),
    ("assist", "/əˈsɪst/", "v.", "协助；帮助"),
    ("associate", "/əˈsəʊsieɪt/", "v./n.", "关联；联系；同事"),
    ("assume", "/əˈsjuːm/", "v.", "假设；假定；承担"),
    ("assure", "/əˈʃʊər/", "v.", "保证；使确信"),
    ("asynchronous", "/eɪˈsɪŋkrənəs/", "adj.", "异步的；非同步的"),
    ("attach", "/əˈtætʃ/", "v.", "附加；贴上；连接"),
    ("attain", "/əˈteɪn/", "v.", "达到；获得"),
    ("attempt", "/əˈtempt/", "v./n.", "尝试；企图"),
    ("attribute", "/əˈtrɪbjuːt/", "v./n.", "归因于；属性；特征"),
    ("authentic", "/ɔːˈθentɪk/", "adj.", "真实的；地道的；正宗的"),
    ("authorize", "/ˈɔːθəraɪz/", "v.", "授权；批准"),
    ("autonomous", "/ɔːˈtɒnəməs/", "adj.", "自主的；自治的"),
    ("available", "/əˈveɪləbl/", "adj.", "可用的；有空的"),
    ("aware", "/əˈweər/", "adj.", "意识到的；察觉的"),
    ("bandwidth", "/ˈbændwɪdθ/", "n.", "带宽；处理能力"),
    ("barrier", "/ˈbæriər/", "n.", "障碍；屏障"),
    ("benchmark", "/ˈbentʃmɑːrk/", "n./v.", "基准；性能测试"),
    ("beneficial", "/ˌbenɪˈfɪʃl/", "adj.", "有益的；有利的"),
    ("bias", "/ˈbaɪəs/", "n./v.", "偏见；偏差；偏置"),
    ("binary", "/ˈbaɪnəri/", "adj./n.", "二进制的；二元的；可执行文件"),
    ("boost", "/buːst/", "v./n.", "提升；增强；推动"),
    ("bottleneck", "/ˈbɒtlnek/", "n.", "瓶颈；卡点"),
    ("boundary", "/ˈbaʊndri/", "n.", "边界；分界线"),
    ("breakthrough", "/ˈbreɪkθruː/", "n.", "突破；重大进展"),
    ("brief", "/briːf/", "adj./n.", "简短的；摘要；简介"),
    ("broadcast", "/ˈbrɔːdkɑːst/", "v./n.", "广播；播送"),
    ("buffer", "/ˈbʌfər/", "n./v.", "缓冲区；缓冲"),
    ("cache", "/kæʃ/", "n./v.", "缓存；高速缓冲存储器"),
    ("calibrate", "/ˈkælɪbreɪt/", "v.", "校准；标定"),
    ("candidate", "/ˈkændɪdət/", "n.", "候选人；候选项"),
    ("capable", "/ˈkeɪpəbl/", "adj.", "有能力的；能胜任的"),
    ("capacity", "/kəˈpæsəti/", "n.", "容量；能力；产能"),
    ("capture", "/ˈkæptʃər/", "v./n.", "捕获；截取；录制"),
    ("category", "/ˈkætəɡəri/", "n.", "类别；分类"),
    ("cease", "/siːs/", "v.", "停止；终止"),
    ("challenge", "/ˈtʃælɪndʒ/", "n./v.", "挑战；质疑"),
    ("channel", "/ˈtʃænl/", "n.", "频道；声道；通道"),
    ("characteristic", "/ˌkærəktəˈrɪstɪk/", "n./adj.", "特征；特性；特有的"),
    ("chronic", "/ˈkrɒnɪk/", "adj.", "慢性的；长期的"),
    ("circumstance", "/ˈsɜːrkəmstæns/", "n.", "环境；情况；境遇"),
    ("cite", "/saɪt/", "v.", "引用；举例"),
    ("clarify", "/ˈklærəfaɪ/", "v.", "澄清；阐明"),
    ("classify", "/ˈklæsɪfaɪ/", "v.", "分类；归类"),
    ("codec", "/ˈkəʊdek/", "n.", "编解码器"),
    ("coherent", "/kəʊˈhɪərənt/", "adj.", "连贯的；一致的；清晰的"),
    ("coincide", "/ˌkəʊɪnˈsaɪd/", "v.", "同时发生；吻合"),
    ("collaborate", "/kəˈlæbəreɪt/", "v.", "合作；协作"),
    ("collapse", "/kəˈlæps/", "v./n.", "崩溃；倒塌；折叠"),
    ("combine", "/kəmˈbaɪn/", "v.", "结合；合并"),
    ("commit", "/kəˈmɪt/", "v.", "提交；承诺；投入"),
    ("compact", "/kəmˈpækt/", "adj.", "紧凑的；小巧的"),
    ("compatible", "/kəmˈpætəbl/", "adj.", "兼容的；相容的"),
    ("compelling", "/kəmˈpelɪŋ/", "adj.", "引人注目的；令人信服的"),
    ("compensate", "/ˈkɒmpenseɪt/", "v.", "补偿；弥补"),
    ("compile", "/kəmˈpaɪl/", "v.", "编译；汇编；整理"),
    ("complement", "/ˈkɒmplɪment/", "v./n.", "补充；相辅相成"),
    ("complex", "/ˈkɒmpleks/", "adj.", "复杂的；综合的"),
    ("comply", "/kəmˈplaɪ/", "v.", "遵守；遵从；合规"),
    ("component", "/kəmˈpəʊnənt/", "n.", "组件；部件；成分"),
    ("comprehensive", "/ˌkɒmprɪˈhensɪv/", "adj.", "全面的；综合的"),
    ("compress", "/kəmˈpres/", "v.", "压缩；精简"),
    ("compromise", "/ˈkɒmprəmaɪz/", "n./v.", "妥协；折中；危及"),
    ("compute", "/kəmˈpjuːt/", "v.", "计算；运算"),
    ("conceive", "/kənˈsiːv/", "v.", "构想；设想"),
    ("concentrate", "/ˈkɒnsntreɪt/", "v.", "集中；专注"),
    ("concept", "/ˈkɒnsept/", "n.", "概念；观念"),
    ("conclude", "/kənˈkluːd/", "v.", "得出结论；结束"),
    ("concurrent", "/kənˈkʌrənt/", "adj.", "并发的；同时发生的"),
    ("conduct", "/kənˈdʌkt/", "v./n.", "进行；实施；行为"),
    ("configure", "/kənˈfɪɡər/", "v.", "配置；设定"),
    ("confirm", "/kənˈfɜːrm/", "v.", "确认；证实"),
    ("conflict", "/ˈkɒnflɪkt/", "n./v.", "冲突；矛盾"),
    ("conform", "/kənˈfɔːrm/", "v.", "符合；遵守"),
    ("confront", "/kənˈfrʌnt/", "v.", "面对；直面"),
    ("consensus", "/kənˈsensəs/", "n.", "共识；一致意见"),
    ("consequence", "/ˈkɒnsɪkwəns/", "n.", "后果；结果"),
    ("conserve", "/kənˈsɜːrv/", "v.", "保护；节约"),
    ("considerable", "/kənˈsɪdərəbl/", "adj.", "相当大的；可观的"),
    ("consistent", "/kənˈsɪstənt/", "adj.", "一致的；稳定的；连贯的"),
    ("constant", "/ˈkɒnstənt/", "adj./n.", "恒定的；持续的；常量"),
    ("constitute", "/ˈkɒnstɪtjuːt/", "v.", "构成；组成"),
    ("constraint", "/kənˈstreɪnt/", "n.", "约束；限制条件"),
    ("construct", "/kənˈstrʌkt/", "v.", "构建；建造"),
    ("consume", "/kənˈsjuːm/", "v.", "消耗；消费"),
    ("container", "/kənˈteɪnər/", "n.", "容器；封装格式"),
    ("contemporary", "/kənˈtemprəri/", "adj.", "当代的；同时代的"),
    ("context", "/ˈkɒntekst/", "n.", "上下文；语境；背景"),
    ("continuous", "/kənˈtɪnjuəs/", "adj.", "连续的；持续的"),
    ("contradict", "/ˌkɒntrəˈdɪkt/", "v.", "反驳；与……矛盾"),
    ("contrast", "/ˈkɒntrɑːst/", "n./v.", "对比；对比度"),
    ("contribute", "/kənˈtrɪbjuːt/", "v.", "贡献；促成"),
    ("controversial", "/ˌkɒntrəˈvɜːrʃl/", "adj.", "有争议的"),
    ("conventional", "/kənˈvenʃənl/", "adj.", "传统的；常规的"),
    ("converge", "/kənˈvɜːrdʒ/", "v.", "汇聚；收敛"),
    ("convert", "/kənˈvɜːrt/", "v.", "转换；转码"),
    ("convey", "/kənˈveɪ/", "v.", "传达；表达；传递"),
    ("convince", "/kənˈvɪns/", "v.", "使信服；说服"),
    ("coordinate", "/kəʊˈɔːrdɪneɪt/", "v./n.", "协调；坐标"),
    ("core", "/kɔːr/", "n./adj.", "核心；核心的"),
    ("correlate", "/ˈkɒrəleɪt/", "v.", "相关联；对应"),
    ("correspond", "/ˌkɒrəˈspɒnd/", "v.", "对应；符合；通信"),
    ("crucial", "/ˈkruːʃl/", "adj.", "至关重要的；关键的"),
    ("cumulative", "/ˈkjuːmjələtɪv/", "adj.", "累计的；累积的"),
    ("cursor", "/ˈkɜːrsər/", "n.", "光标；游标"),
    ("custom", "/ˈkʌstəm/", "adj./n.", "自定义的；定制的；习俗"),
    ("cycle", "/ˈsaɪkl/", "n./v.", "周期；循环"),
    ("debug", "/ˌdiːˈbʌɡ/", "v.", "调试；排查故障"),
    ("decade", "/ˈdekeɪd/", "n.", "十年"),
    ("decline", "/dɪˈklaɪn/", "v./n.", "下降；婉拒；衰退"),
    ("decode", "/ˌdiːˈkəʊd/", "v.", "解码；破译"),
    ("dedicate", "/ˈdedɪkeɪt/", "v.", "致力于；奉献；专用"),
    ("deduce", "/dɪˈdjuːs/", "v.", "推断；演绎"),
    ("default", "/dɪˈfɔːlt/", "n./v.", "默认；缺省；违约"),
    ("defect", "/ˈdiːfekt/", "n.", "缺陷；瑕疵"),
    ("defer", "/dɪˈfɜːr/", "v.", "推迟；延迟执行"),
    ("define", "/dɪˈfaɪn/", "v.", "定义；界定"),
    ("degrade", "/dɪˈɡreɪd/", "v.", "降级；退化；画质下降"),
    ("delay", "/dɪˈleɪ/", "n./v.", "延迟；耽搁"),
    ("delegate", "/ˈdelɪɡeɪt/", "v./n.", "委派；委托；代表"),
    ("deliberate", "/dɪˈlɪbərət/", "adj.", "故意的；深思熟虑的"),
    ("deliver", "/dɪˈlɪvər/", "v.", "交付；传递；发表"),
    ("demonstrate", "/ˈdemənstreɪt/", "v.", "演示；证明；展示"),
    ("denoise", "/diːˈnɔɪz/", "v.", "降噪；去除噪点"),
    ("dense", "/dens/", "adj.", "密集的；稠密的"),
    ("deny", "/dɪˈnaɪ/", "v.", "否认；拒绝"),
    ("depend", "/dɪˈpend/", "v.", "依赖；取决于"),
    ("depict", "/dɪˈpɪkt/", "v.", "描绘；刻画"),
    ("deploy", "/dɪˈplɔɪ/", "v.", "部署；配置"),
    ("derive", "/dɪˈraɪv/", "v.", "推导；源于；派生"),
    ("describe", "/dɪˈskraɪb/", "v.", "描述；形容"),
    ("designate", "/ˈdezɪɡneɪt/", "v.", "指定；指派"),
    ("despite", "/dɪˈspaɪt/", "prep.", "尽管；不管"),
    ("destination", "/ˌdestɪˈneɪʃn/", "n.", "目的地；目标位置"),
    ("detect", "/dɪˈtekt/", "v.", "检测；探测；发现"),
    ("deteriorate", "/dɪˈtɪəriəreɪt/", "v.", "恶化；变坏"),
    ("determine", "/dɪˈtɜːrmɪn/", "v.", "决定；确定；测定"),
    ("develop", "/dɪˈveləp/", "v.", "开发；发展；培养"),
    ("deviate", "/ˈdiːvieɪt/", "v.", "偏离；背离"),
    ("device", "/dɪˈvaɪs/", "n.", "设备；装置"),
    ("devote", "/dɪˈvəʊt/", "v.", "投入；献身于"),
    ("diagnose", "/ˌdaɪəɡˈnəʊz/", "v.", "诊断；分析问题"),
    ("dialogue", "/ˈdaɪəlɒɡ/", "n.", "对话；对白"),
    ("differentiate", "/ˌdɪfəˈrenʃieɪt/", "v.", "区分；鉴别"),
    ("diffuse", "/dɪˈfjuːz/", "v./adj.", "扩散；漫射"),
    ("dimension", "/daɪˈmenʃn/", "n.", "维度；尺寸"),
    ("diminish", "/dɪˈmɪnɪʃ/", "v.", "减少；削弱"),
    ("directory", "/daɪˈrektəri/", "n.", "目录；文件夹"),
    ("discard", "/dɪsˈkɑːrd/", "v.", "丢弃；抛弃"),
    ("discipline", "/ˈdɪsəplɪn/", "n.", "学科；纪律；训练"),
    ("disclose", "/dɪsˈkləʊz/", "v.", "披露；公开"),
    ("discover", "/dɪˈskʌvər/", "v.", "发现；发掘"),
    ("discrete", "/dɪˈskriːt/", "adj.", "离散的；独立的"),
    ("dispatch", "/dɪˈspætʃ/", "v./n.", "调度；派发；发送"),
    ("display", "/dɪˈspleɪ/", "v./n.", "显示；显示器；展示"),
    ("dispose", "/dɪˈspəʊz/", "v.", "处理；释放资源"),
    ("disrupt", "/dɪsˈrʌpt/", "v.", "中断；颠覆；扰乱"),
    ("distinct", "/dɪˈstɪŋkt/", "adj.", "明显的；截然不同的"),
    ("distinguish", "/dɪˈstɪŋɡwɪʃ/", "v.", "区分；辨别"),
    ("distort", "/dɪˈstɔːrt/", "v.", "扭曲；失真"),
    ("distribute", "/dɪˈstrɪbjuːt/", "v.", "分发；分布；分配"),
    ("diverse", "/daɪˈvɜːrs/", "adj.", "多样的；不同的"),
    ("domain", "/dəʊˈmeɪn/", "n.", "领域；域名；作用域"),
    ("dominant", "/ˈdɒmɪnənt/", "adj.", "占主导地位的；显性的"),
    ("draft", "/drɑːft/", "n./v.", "草稿；起草"),
    ("dramatic", "/drəˈmætɪk/", "adj.", "戏剧性的；显著的"),
    ("drastic", "/ˈdræstɪk/", "adj.", "剧烈的；大刀阔斧的"),
    ("duplicate", "/ˈdjuːplɪkeɪt/", "v./n.", "复制；重复项"),
    ("duration", "/djuˈreɪʃn/", "n.", "持续时间；时长"),
    ("dynamic", "/daɪˈnæmɪk/", "adj.", "动态的；有活力的"),
    ("echo", "/ˈekəʊ/", "n./v.", "回声；回响"),
    ("efficient", "/ɪˈfɪʃnt/", "adj.", "高效的；有效率的"),
    ("elaborate", "/ɪˈlæbərət/", "adj./v.", "详尽的；精心制作的；详细阐述"),
    ("element", "/ˈelɪmənt/", "n.", "元素；要素"),
    ("elevate", "/ˈelɪveɪt/", "v.", "提升；抬高"),
    ("eligible", "/ˈelɪdʒəbl/", "adj.", "符合条件的；有资格的"),
    ("eliminate", "/ɪˈlɪmɪneɪt/", "v.", "消除；排除"),
    ("embed", "/ɪmˈbed/", "v.", "嵌入；内嵌"),
    ("emerge", "/ɪˈmɜːrdʒ/", "v.", "出现；浮现；兴起"),
    ("emit", "/ɪˈmɪt/", "v.", "发出；发射；触发事件"),
    ("emphasis", "/ˈemfəsɪs/", "n.", "强调；重点"),
    ("empirical", "/ɪmˈpɪrɪkl/", "adj.", "经验的；实证的"),
    ("enable", "/ɪˈneɪbl/", "v.", "启用；使能够"),
    ("encode", "/ɪnˈkəʊd/", "v.", "编码；加密"),
    ("encounter", "/ɪnˈkaʊntər/", "v./n.", "遇到；遭遇"),
    ("encrypt", "/ɪnˈkrɪpt/", "v.", "加密"),
    ("endeavor", "/ɪnˈdevər/", "n./v.", "努力；尝试"),
    ("endorse", "/ɪnˈdɔːrs/", "v.", "背书；赞同；认可"),
    ("endure", "/ɪnˈdjʊər/", "v.", "忍受；持续；经受"),
    ("enforce", "/ɪnˈfɔːrs/", "v.", "强制执行；实施"),
    ("engage", "/ɪnˈɡeɪdʒ/", "v.", "参与；吸引；从事"),
    ("enhance", "/ɪnˈhɑːns/", "v.", "增强；提高；改善画质"),
    ("enormous", "/ɪˈnɔːrməs/", "adj.", "巨大的；庞大的"),
    ("ensure", "/ɪnˈʃʊər/", "v.", "确保；保证"),
    ("enterprise", "/ˈentərpraɪz/", "n.", "企业；事业"),
    ("entity", "/ˈentəti/", "n.", "实体；独立存在物"),
    ("environment", "/ɪnˈvaɪrənmənt/", "n.", "环境；运行环境"),
    ("episode", "/ˈepɪsəʊd/", "n.", "剧集的一集；插曲"),
    ("equilibrium", "/ˌiːkwɪˈlɪbriəm/", "n.", "平衡；均衡状态"),
    ("equivalent", "/ɪˈkwɪvələnt/", "adj./n.", "等价的；等效物"),
    ("erode", "/ɪˈrəʊd/", "v.", "侵蚀；削弱"),
    ("essential", "/ɪˈsenʃl/", "adj.", "必不可少的；本质的"),
    ("establish", "/ɪˈstæblɪʃ/", "v.", "建立；确立"),
    ("estimate", "/ˈestɪmeɪt/", "v./n.", "估计；估算"),
    ("ethical", "/ˈeθɪkl/", "adj.", "伦理的；道德的"),
    ("evaluate", "/ɪˈvæljueɪt/", "v.", "评估；求值"),
    ("eventually", "/ɪˈventʃuəli/", "adv.", "最终；终于"),
    ("evidence", "/ˈevɪdəns/", "n.", "证据；依据"),
    ("evident", "/ˈevɪdənt/", "adj.", "明显的；显然的"),
    ("evolve", "/ɪˈvɒlv/", "v.", "演变；进化；演进"),
    ("exceed", "/ɪkˈsiːd/", "v.", "超过；超出"),
    ("exception", "/ɪkˈsepʃn/", "n.", "例外；程序异常"),
    ("exclude", "/ɪkˈskluːd/", "v.", "排除；不包括"),
    ("exclusive", "/ɪkˈskluːsɪv/", "adj.", "独占的；专有的"),
    ("execute", "/ˈeksɪkjuːt/", "v.", "执行；运行"),
    ("exhaust", "/ɪɡˈzɔːst/", "v.", "耗尽；使筋疲力尽"),
    ("exhibit", "/ɪɡˈzɪbɪt/", "v./n.", "展示；表现出"),
    ("expand", "/ɪkˈspænd/", "v.", "扩展；展开；膨胀"),
    ("expect", "/ɪkˈspekt/", "v.", "期望；预期"),
    ("explicit", "/ɪkˈsplɪsɪt/", "adj.", "明确的；显式的"),
    ("exploit", "/ɪkˈsplɔɪt/", "v./n.", "利用；开发；漏洞利用"),
    ("explore", "/ɪkˈsplɔːr/", "v.", "探索；研究"),
    ("export", "/ɪkˈspɔːrt/", "v./n.", "导出；出口"),
    ("expose", "/ɪkˈspəʊz/", "v.", "暴露；曝光；公开接口"),
    ("extend", "/ɪkˈstend/", "v.", "延长；扩展"),
    ("external", "/ɪkˈstɜːrnl/", "adj.", "外部的；外挂的"),
    ("extract", "/ɪkˈstrækt/", "v./n.", "提取；抽取；摘录"),
    ("extraordinary", "/ɪkˈstrɔːrdnri/", "adj.", "非凡的；卓越的"),
    ("facilitate", "/fəˈsɪlɪteɪt/", "v.", "促进；使便利"),
    ("factor", "/ˈfæktər/", "n.", "因素；系数"),
    ("fade", "/feɪd/", "v.", "淡入淡出；褪色"),
    ("fallback", "/ˈfɔːlbæk/", "n.", "回退方案；降级机制"),
    ("familiar", "/fəˈmɪliər/", "adj.", "熟悉的；常见的"),
    ("fascinating", "/ˈfæsɪneɪtɪŋ/", "adj.", "迷人的；极有吸引力的"),
    ("feasible", "/ˈfiːzəbl/", "adj.", "可行的；切实可行的"),
    ("feature", "/ˈfiːtʃər/", "n./v.", "特性；功能；以……为特色"),
    ("feedback", "/ˈfiːdbæk/", "n.", "反馈；意见"),
    ("fetch", "/fetʃ/", "v.", "拉取；获取"),
    ("fidelity", "/fɪˈdeləti/", "n.", "保真度；高保真；忠实度"),
    ("filter", "/ˈfɪltər/", "n./v.", "滤镜；过滤器；筛选"),
    ("finite", "/ˈfaɪnaɪt/", "adj.", "有限的"),
    ("firmware", "/ˈfɜːrmweər/", "n.", "固件"),
    ("flexible", "/ˈfleksəbl/", "adj.", "灵活的；弹性的"),
    ("fluctuate", "/ˈflʌktʃueɪt/", "v.", "波动；起伏"),
    ("fluent", "/ˈfluːənt/", "adj.", "流利的；流畅的"),
    ("focus", "/ˈfəʊkəs/", "v./n.", "聚焦；焦点；专注"),
    ("format", "/ˈfɔːrmæt/", "n./v.", "格式；排版"),
    ("formula", "/ˈfɔːrmjələ/", "n.", "公式；方案"),
    ("foster", "/ˈfɒstər/", "v.", "培养；促进"),
    ("foundation", "/faʊnˈdeɪʃn/", "n.", "基础；地基；基金会"),
    ("fraction", "/ˈfrækʃn/", "n.", "分数；一小部分"),
    ("fragment", "/ˈfræɡmənt/", "n./v.", "片段；碎片；分片"),
    ("frame", "/freɪm/", "n./v.", "帧；画面；框架"),
    ("framework", "/ˈfreɪmwɜːrk/", "n.", "框架；体系"),
    ("frequency", "/ˈfriːkwənsi/", "n.", "频率；频次"),
    ("friction", "/ˈfrɪkʃn/", "n.", "摩擦；阻力"),
    ("frontier", "/frʌnˈtɪər/", "n.", "前沿；边界"),
    ("fulfill", "/fʊlˈfɪl/", "v.", "履行；实现；满足"),
    ("fundamental", "/ˌfʌndəˈmentl/", "adj.", "基本的；根本的"),
    ("gain", "/ɡeɪn/", "v./n.", "获得；音频增益"),
    ("gamma", "/ˈɡæmə/", "n.", "伽马值（亮度曲线）"),
    ("generate", "/ˈdʒenəreɪt/", "v.", "生成；产生"),
    ("genre", "/ˈʒɒnrə/", "n.", "类型；流派；影片分类"),
    ("genuine", "/ˈdʒenjuɪn/", "adj.", "真正的；真诚的；正版的"),
    ("gesture", "/ˈdʒestʃər/", "n.", "手势；姿态"),
    ("global", "/ˈɡləʊbl/", "adj.", "全局的；全球的"),
    ("gradient", "/ˈɡreɪdiənt/", "n.", "渐变；梯度"),
    ("gradual", "/ˈɡrædʒuəl/", "adj.", "逐渐的；渐进的"),
    ("grant", "/ɡrɑːnt/", "v./n.", "授予；允许；补助"),
    ("gravity", "/ˈɡrævəti/", "n.", "重力；引力；严重性"),
    ("guarantee", "/ˌɡærənˈtiː/", "v./n.", "保证；担保"),
    ("hardware", "/ˈhɑːrdweər/", "n.", "硬件"),
    ("harmony", "/ˈhɑːrməni/", "n.", "和谐；协调"),
    ("heuristic", "/hjʊəˈrɪstɪk/", "adj./n.", "启发式的；启发算法"),
    ("hierarchy", "/ˈhaɪərɑːrki/", "n.", "层级；层次结构"),
    ("highlight", "/ˈhaɪlaɪt/", "v./n.", "高亮；强调；精彩片段"),
    ("horizon", "/həˈraɪzn/", "n.", "地平线；视野"),
    ("host", "/həʊst/", "n./v.", "主机；宿主；托管"),
    ("hypothesis", "/haɪˈpɒθəsɪs/", "n.", "假设；假说"),
    ("identical", "/aɪˈdentɪkl/", "adj.", "完全相同的"),
    ("identify", "/aɪˈdentɪfaɪ/", "v.", "识别；辨认；确定"),
    ("idle", "/ˈaɪdl/", "adj.", "空闲的；闲置的"),
    ("ignore", "/ɪɡˈnɔːr/", "v.", "忽略；无视"),
    ("illustrate", "/ˈɪləstreɪt/", "v.", "说明；阐明；配图"),
    ("immerse", "/ɪˈmɜːrs/", "v.", "沉浸；使专注"),
    ("impact", "/ˈɪmpækt/", "n./v.", "影响；冲击"),
    ("implement", "/ˈɪmplɪment/", "v.", "实现；实施；贯彻"),
    ("implication", "/ˌɪmplɪˈkeɪʃn/", "n.", "含义；潜在影响；暗示"),
    ("implicit", "/ɪmˈplɪsɪt/", "adj.", "隐式的；含蓄的"),
    ("imply", "/ɪmˈplaɪ/", "v.", "暗示；意味着"),
    ("import", "/ɪmˈpɔːrt/", "v./n.", "导入；进口"),
    ("impose", "/ɪmˈpəʊz/", "v.", "强加；施加"),
    ("improve", "/ɪmˈpruːv/", "v.", "改进；提高"),
    ("incentive", "/ɪnˈsentɪv/", "n.", "激励；动机"),
    ("incident", "/ˈɪnsɪdənt/", "n.", "事件；事故"),
    ("incline", "/ɪnˈklaɪn/", "v.", "倾向于；倾斜"),
    ("incorporate", "/ɪnˈkɔːrpəreɪt/", "v.", "合并；纳入；包含"),
    ("increment", "/ˈɪŋkrəmənt/", "n./v.", "增量；递增"),
    ("index", "/ˈɪndeks/", "n./v.", "索引；指数；建立索引"),
    ("indicate", "/ˈɪndɪkeɪt/", "v.", "表明；指示"),
    ("indispensable", "/ˌɪndɪˈspensəbl/", "adj.", "不可或缺的"),
    ("individual", "/ˌɪndɪˈvɪdʒuəl/", "adj./n.", "个人的；单独的；个体"),
    ("induce", "/ɪnˈdjuːs/", "v.", "诱发；引起；归纳"),
    ("inevitable", "/ɪnˈevɪtəbl/", "adj.", "不可避免的；必然的"),
    ("infer", "/ɪnˈfɜːr/", "v.", "推断；推理"),
    ("inference", "/ˈɪnfərəns/", "n.", "推理；模型推理"),
    ("infinite", "/ˈɪnfɪnət/", "adj.", "无限的；无穷的"),
    ("infrastructure", "/ˈɪnfrəstrʌktʃər/", "n.", "基础设施；底层架构"),
    ("inherent", "/ɪnˈhɪərənt/", "adj.", "固有的；内在的"),
    ("inhibit", "/ɪnˈhɪbɪt/", "v.", "抑制；阻止"),
    ("initial", "/ɪˈnɪʃl/", "adj.", "初始的；最初的"),
    ("initiate", "/ɪˈnɪʃieɪt/", "v.", "发起；启动"),
    ("inject", "/ɪnˈdʒekt/", "v.", "注入；插入"),
    ("innovate", "/ˈɪnəveɪt/", "v.", "创新；革新"),
    ("input", "/ˈɪnpʊt/", "n./v.", "输入；投入"),
    ("insight", "/ˈɪnsaɪt/", "n.", "洞察；深刻见解"),
    ("inspect", "/ɪnˈspekt/", "v.", "检查；审查"),
    ("inspire", "/ɪnˈspaɪər/", "v.", "启发；鼓舞"),
    ("install", "/ɪnˈstɔːl/", "v.", "安装"),
    ("instance", "/ˈɪnstəns/", "n.", "实例；例子"),
    ("instant", "/ˈɪnstənt/", "adj./n.", "即时的；瞬间的"),
    ("instead", "/ɪnˈsted/", "adv.", "相反；反而；代替"),
    ("institute", "/ˈɪnstɪtjuːt/", "n./v.", "研究所；学院；建立"),
    ("instruction", "/ɪnˈstrʌkʃn/", "n.", "指令；说明；指导"),
    ("instrument", "/ˈɪnstrəmənt/", "n.", "仪器；乐器；工具"),
    ("integrate", "/ˈɪntɪɡreɪt/", "v.", "集成；整合；融合"),
    ("integrity", "/ɪnˈteɡrəti/", "n.", "完整性；正直；数据校验"),
    ("intelligent", "/ɪnˈtelɪdʒənt/", "adj.", "智能的；聪明的"),
    ("intense", "/ɪnˈtens/", "adj.", "强烈的；紧张的"),
    ("intensive", "/ɪnˈtensɪv/", "adj.", "精深的；密集的（如精听）"),
    ("interact", "/ˌɪntərˈækt/", "v.", "交互；互动"),
    ("interface", "/ˈɪntərfeɪs/", "n.", "界面；接口"),
    ("interfere", "/ˌɪntərˈfɪər/", "v.", "干扰；干涉"),
    ("intermediate", "/ˌɪntərˈmiːdiət/", "adj.", "中间的；中级的"),
    ("internal", "/ɪnˈtɜːrnl/", "adj.", "内部的；内置的"),
    ("interpret", "/ɪnˈtɜːrprət/", "v.", "解释；口译；解读"),
    ("interrupt", "/ˌɪntəˈrʌpt/", "v.", "中断；打断"),
    ("interval", "/ˈɪntərvl/", "n.", "间隔；区间；句间停顿"),
    ("intervene", "/ˌɪntərˈviːn/", "v.", "干预；介入"),
    ("intimate", "/ˈɪntɪmət/", "adj.", "亲密的；详尽的"),
    ("intricate", "/ˈɪntrɪkət/", "adj.", "错综复杂的；精细的"),
    ("intrinsic", "/ɪnˈtrɪnzɪk/", "adj.", "固有的；本质的"),
    ("intuitive", "/ɪnˈtjuːɪtɪv/", "adj.", "直观的；直觉的"),
    ("invalid", "/ɪnˈvælɪd/", "adj.", "无效的；非法的"),
    ("invariant", "/ɪnˈveəriənt/", "n./adj.", "不变量；不变的"),
    ("investigate", "/ɪnˈvestɪɡeɪt/", "v.", "调查；研究"),
    ("invoke", "/ɪnˈvəʊk/", "v.", "调用；唤起"),
    ("involve", "/ɪnˈvɒlv/", "v.", "涉及；包含；参与"),
    ("isolate", "/ˈaɪsəleɪt/", "v.", "隔离；孤立"),
    ("issue", "/ˈɪʃuː/", "n./v.", "问题；议题；发布"),
    ("iterate", "/ˈɪtəreɪt/", "v.", "迭代；重复执行"),
    ("justify", "/ˈdʒʌstɪfaɪ/", "v.", "证明合理；辩护；两端对齐"),
    ("kernel", "/ˈkɜːrnl/", "n.", "内核；核心"),
    ("keyframe", "/ˈkiːfreɪm/", "n.", "关键帧"),
    ("latency", "/ˈleɪtənsi/", "n.", "延迟；响应耗时"),
    ("launch", "/lɔːntʃ/", "v./n.", "启动；发布；发射"),
    ("layer", "/ˈleɪər/", "n.", "图层；层"),
    ("layout", "/ˈleɪaʊt/", "n.", "布局；排版"),
    ("legacy", "/ˈleɡəsi/", "n./adj.", "遗留的；旧版"),
    ("legitimate", "/lɪˈdʒɪtɪmət/", "adj.", "合法的；正当的"),
    ("leverage", "/ˈliːvərɪdʒ/", "v./n.", "充分利用；杠杆"),
    ("library", "/ˈlaɪbrəri/", "n.", "媒体库；程序库；图书馆"),
    ("license", "/ˈlaɪsns/", "n.", "许可证；授权"),
    ("likely", "/ˈlaɪkli/", "adj./adv.", "可能的；很可能"),
    ("linear", "/ˈlɪniər/", "adj.", "线性的"),
    ("linguistic", "/lɪŋˈɡwɪstɪk/", "adj.", "语言的；语言学的"),
    ("literal", "/ˈlɪtərəl/", "adj.", "字面的；逐字的"),
    ("local", "/ˈləʊkl/", "adj.", "本地的；局部的"),
    ("locate", "/ləʊˈkeɪt/", "v.", "定位；查找位置"),
    ("logic", "/ˈlɒdʒɪk/", "n.", "逻辑；逻辑学"),
    ("loop", "/luːp/", "n./v.", "循环；A-B 复读"),
    ("lossless", "/ˈlɒsləs/", "adj.", "无损的（音质/画质）"),
    ("luminance", "/ˈluːmɪnəns/", "n.", "亮度；流明"),
    ("magnitude", "/ˈmæɡnɪtjuːd/", "n.", "量级；规模；重要性"),
    ("maintain", "/meɪnˈteɪn/", "v.", "维护；保持；主张"),
    ("major", "/ˈmeɪdʒər/", "adj.", "主要的；重大的"),
    ("manifest", "/ˈmænɪfest/", "n./v.", "清单；表明；显现"),
    ("manipulate", "/məˈnɪpjuleɪt/", "v.", "操纵；操控；处理"),
    ("manual", "/ˈmænjuəl/", "adj./n.", "手动的；手册"),
    ("margin", "/ˈmɑːrdʒɪn/", "n.", "边距；余量；利润率"),
    ("massive", "/ˈmæsɪv/", "adj.", "大规模的；巨大的"),
    ("master", "/ˈmɑːstər/", "v./n.", "掌握；精通；母带"),
    ("matrix", "/ˈmeɪtrɪks/", "n.", "矩阵；母体"),
    ("mature", "/məˈtʃʊər/", "adj.", "成熟的"),
    ("maximize", "/ˈmæksɪmaɪz/", "v.", "最大化"),
    ("mechanism", "/ˈmekənɪzəm/", "n.", "机制；机理"),
    ("media", "/ˈmiːdiə/", "n.", "媒体；音视频资源"),
    ("mediate", "/ˈmiːdieɪt/", "v.", "调解；斡旋"),
    ("memory", "/ˈmeməri/", "n.", "内存；记忆"),
    ("merge", "/mɜːrdʒ/", "v.", "合并；融合"),
    ("metadata", "/ˈmetədeɪtə/", "n.", "元数据（封面/简介/编码信息）"),
    ("method", "/ˈmeθəd/", "n.", "方法；函数"),
    ("metric", "/ˈmetrɪk/", "n.", "指标；度量标准"),
    ("migrate", "/maɪˈɡreɪt/", "v.", "迁移；移居"),
    ("minimal", "/ˈmɪnɪməl/", "adj.", "极简的；最小的"),
    ("minimize", "/ˈmɪnɪmaɪz/", "v.", "最小化；减到最少"),
    ("minor", "/ˈmaɪnər/", "adj.", "次要的；轻微的"),
    ("mirror", "/ˈmɪrər/", "n./v.", "镜像；镜子；反射"),
    ("mitigate", "/ˈmɪtɪɡeɪt/", "v.", "缓解；减轻"),
    ("mobile", "/ˈməʊbaɪl/", "adj.", "移动的；手机端的"),
    ("mode", "/məʊd/", "n.", "模式；方式"),
    ("moderate", "/ˈmɒdərət/", "adj.", "适度的；中等的"),
    ("modify", "/ˈmɒdɪfaɪ/", "v.", "修改；更改"),
    ("module", "/ˈmɒdjuːl/", "n.", "模块；组件"),
    ("momentum", "/məʊˈmentəm/", "n.", "势头；动量"),
    ("monitor", "/ˈmɒnɪtər/", "v./n.", "监控；显示器"),
    ("monochrome", "/ˈmɒnəkrəʊm/", "adj.", "单色的；黑白的"),
    ("motion", "/ˈməʊʃn/", "n.", "运动；动态画面"),
    ("motivate", "/ˈməʊtɪveɪt/", "v.", "激励；激发"),
    ("mount", "/maʊnt/", "v.", "挂载（磁盘/云盘/NAS）"),
    ("multiple", "/ˈmʌltɪpl/", "adj.", "多个的；多重的"),
    ("mute", "/mjuːt/", "v./adj.", "静音；无声的"),
    ("mutual", "/ˈmjuːtʃuəl/", "adj.", "相互的；共同的"),
    ("narrative", "/ˈnærətɪv/", "n.", "叙事；旁白；故事"),
    ("native", "/ˈneɪtɪv/", "adj.", "原生的；母语的；本地的"),
    ("navigate", "/ˈnævɪɡeɪt/", "v.", "导航；浏览"),
    ("necessary", "/ˈnesəsəri/", "adj.", "必要的；必需的"),
    ("neglect", "/nɪˈɡlekt/", "v.", "忽视；忽略"),
    ("negotiate", "/nɪˈɡəʊʃieɪt/", "v.", "协商；谈判"),
    ("network", "/ˈnetwɜːrk/", "n.", "网络；局域网"),
    ("neural", "/ˈnjʊərəl/", "adj.", "神经的；神经网络的"),
    ("neutral", "/ˈnjuːtrəl/", "adj.", "中性的；中立的"),
    ("node", "/nəʊd/", "n.", "节点"),
    ("noise", "/nɔɪz/", "n.", "噪声；噪点"),
    ("nominal", "/ˈnɒmɪnl/", "adj.", "名义上的；标称的"),
    ("normalize", "/ˈnɔːrməlaɪz/", "v.", "归一化；标准化；音量均衡"),
    ("notable", "/ˈnəʊtəbl/", "adj.", "显著的；值得注意的"),
    ("notion", "/ˈnəʊʃn/", "n.", "概念；观念；想法"),
    ("novel", "/ˈnɒvl/", "adj./n.", "新颖的；小说"),
    ("nuance", "/ˈnjuːɑːns/", "n.", "细微差别；微妙语气"),
    ("objective", "/əbˈdʒektɪv/", "n./adj.", "目标；客观的"),
    ("oblige", "/əˈblaɪdʒ/", "v.", "迫使；责成"),
    ("obscure", "/əbˈskjʊər/", "adj./v.", "模糊的；冷门的；遮蔽"),
    ("observe", "/əbˈzɜːrv/", "v.", "观察；注意到；遵守"),
    ("obstacle", "/ˈɒbstəkl/", "n.", "障碍；阻碍"),
    ("obtain", "/əbˈteɪn/", "v.", "获得；取得"),
    ("obvious", "/ˈɒbviəs/", "adj.", "明显的；显而易见的"),
    ("occasion", "/əˈkeɪʒn/", "n.", "场合；时机"),
    ("occupy", "/ˈɒkjupaɪ/", "v.", "占据；占用"),
    ("occur", "/əˈkɜːr/", "v.", "发生；出现"),
    ("offline", "/ˌɒfˈlaɪn/", "adj./adv.", "离线的；脱机的"),
    ("offset", "/ˈɒfset/", "n./v.", "偏移量；时间偏移；抵消"),
    ("omit", "/əʊˈmɪt/", "v.", "省略；遗漏"),
    ("ongoing", "/ˈɒnɡəʊɪŋ/", "adj.", "进行中的；持续的"),
    ("opaque", "/əʊˈpeɪk/", "adj.", "不透明的；晦涩的"),
    ("operate", "/ˈɒpəreɪt/", "v.", "操作；运行"),
    ("optimal", "/ˈɒptɪməl/", "adj.", "最优的；最佳的"),
    ("optimize", "/ˈɒptɪmaɪz/", "v.", "优化；使最优化"),
    ("option", "/ˈɒpʃn/", "n.", "选项；选择"),
    ("orchestrate", "/ˈɔːrkɪstreɪt/", "v.", "编排；协调"),
    ("ordinary", "/ˈɔːrdnri/", "adj.", "普通的；平常的"),
    ("orient", "/ˈɔːrient/", "v.", "定位；朝向；适应"),
    ("origin", "/ˈɒrɪdʒɪn/", "n.", "起源；原点；源站"),
    ("original", "/əˈrɪdʒənl/", "adj.", "原始的；原创的；原声的"),
    ("outcome", "/ˈaʊtkʌm/", "n.", "结果；成果"),
    ("outline", "/ˈaʊtlaɪn/", "n./v.", "轮廓；描边；大纲"),
    ("output", "/ˈaʊtpʊt/", "n./v.", "输出；产出"),
    ("overall", "/ˌəʊvərˈɔːl/", "adj./adv.", "总体的；整体上"),
    ("overcome", "/ˌəʊvərˈkʌm/", "v.", "克服；战胜"),
    ("overflow", "/ˌəʊvərˈfləʊ/", "v./n.", "溢出"),
    ("overhead", "/ˈəʊvərhed/", "n.", "系统开销；额外成本"),
    ("overlap", "/ˌəʊvərˈlæp/", "v./n.", "重叠；交叠"),
    ("overlay", "/ˌəʊvərˈleɪ/", "n./v.", "浮层；叠加层；覆盖"),
    ("override", "/ˌəʊvərˈraɪd/", "v.", "覆盖；重写；优先于"),
    ("overwhelm", "/ˌəʊvərˈwelm/", "v.", "压倒；淹没；使不知所措"),
    ("pace", "/peɪs/", "n./v.", "节奏；速度；步调"),
    ("package", "/ˈpækɪdʒ/", "n.", "安装包；软件包"),
    ("panel", "/ˈpænl/", "n.", "面板；控制栏"),
    ("paradigm", "/ˈpærədaɪm/", "n.", "范式；典范"),
    ("paradox", "/ˈpærədɒks/", "n.", "悖论；自相矛盾"),
    ("parallel", "/ˈpærəlel/", "adj.", "并行的；平行的"),
    ("parameter", "/pəˈræmɪtər/", "n.", "参数；指标"),
    ("parse", "/pɑːrs/", "v.", "解析；语法分析"),
    ("partial", "/ˈpɑːrʃl/", "adj.", "部分的；局部的"),
    ("participate", "/pɑːrˈtɪsɪpeɪt/", "v.", "参与；参加"),
    ("particular", "/pərˈtɪkjələr/", "adj.", "特定的；特别的"),
    ("passive", "/ˈpæsɪv/", "adj.", "被动的；消极的"),
    ("patch", "/pætʃ/", "n./v.", "补丁；修补"),
    ("pattern", "/ˈpætrn/", "n.", "模式；规律；图案"),
    ("pause", "/pɔːz/", "v./n.", "暂停；停顿"),
    ("payload", "/ˈpeɪləʊd/", "n.", "有效载荷；数据体"),
    ("peak", "/piːk/", "n.", "峰值；顶峰"),
    ("peculiar", "/pɪˈkjuːliər/", "adj.", "奇特的；特有的"),
    ("pending", "/ˈpendɪŋ/", "adj.", "待处理的；挂起的"),
    ("penetrate", "/ˈpenətreɪt/", "v.", "穿透；渗透"),
    ("perceive", "/pərˈsiːv/", "v.", "感知；察觉；理解"),
    ("perform", "/pərˈfɔːrm/", "v.", "执行；表现；演出"),
    ("performance", "/pərˈfɔːrməns/", "n.", "性能；表现；演出"),
    ("period", "/ˈpɪəriəd/", "n.", "时期；周期；句号"),
    ("permanent", "/ˈpɜːrmənənt/", "adj.", "永久的；长期的"),
    ("permission", "/pərˈmɪʃn/", "n.", "权限；许可"),
    ("persist", "/pərˈsɪst/", "v.", "持久化；坚持；持续存在"),
    ("perspective", "/pərˈspektɪv/", "n.", "视角；观点；透视"),
    ("persuade", "/pərˈsweɪd/", "v.", "说服；劝说"),
    ("phase", "/feɪz/", "n.", "阶段；相位"),
    ("phenomenon", "/fəˈnɒmɪnən/", "n.", "现象；奇迹"),
    ("phonetic", "/fəˈnetɪk/", "adj.", "语音的；音标的"),
    ("phrase", "/freɪz/", "n.", "短语；词组；乐句"),
    ("pipeline", "/ˈpaɪplaɪn/", "n.", "管线；流水线"),
    ("pitch", "/pɪtʃ/", "n.", "音高；音调；推介"),
    ("pixel", "/ˈpɪksl/", "n.", "像素"),
    ("plausible", "/ˈplɔːzəbl/", "adj.", "貌似合理的；可信的"),
    ("playback", "/ˈpleɪbæk/", "n.", "回放；播放"),
    ("playlist", "/ˈpleɪlɪst/", "n.", "播放列表"),
    ("plugin", "/ˈplʌɡɪn/", "n.", "插件；扩展"),
    ("policy", "/ˈpɒləsi/", "n.", "策略；政策"),
    ("polish", "/ˈpɒlɪʃ/", "v./n.", "打磨；润色；抛光"),
    ("poll", "/pəʊl/", "v./n.", "轮询；民调"),
    ("portable", "/ˈpɔːrtəbl/", "adj.", "便携的；绿色免安装的"),
    ("portion", "/ˈpɔːrʃn/", "n.", "部分；份额"),
    ("portrait", "/ˈpɔːrtrət/", "n.", "竖屏；肖像；人像"),
    ("pose", "/pəʊz/", "v.", "提出（问题）；造成；摆姿势"),
    ("position", "/pəˈzɪʃn/", "n./v.", "位置；定位；立场"),
    ("positive", "/ˈpɒzətɪv/", "adj.", "积极的；正面的；正数"),
    ("possess", "/pəˈzes/", "v.", "拥有；具备"),
    ("poster", "/ˈpəʊstər/", "n.", "海报；影片封面"),
    ("potential", "/pəˈtenʃl/", "adj./n.", "潜在的；潜力"),
    ("practical", "/ˈpræktɪkl/", "adj.", "实用的；实际的"),
    ("pragmatic", "/præɡˈmætɪk/", "adj.", "务实的；实用主义的"),
    ("precede", "/prɪˈsiːd/", "v.", "先于；在……之前"),
    ("precise", "/prɪˈsaɪs/", "adj.", "精确的；精准的"),
    ("predict", "/prɪˈdɪkt/", "v.", "预测；预言"),
    ("prefer", "/prɪˈfɜːr/", "v.", "更喜欢；偏好"),
    ("prefix", "/ˈpriːfɪks/", "n.", "前缀"),
    ("preliminary", "/prɪˈlɪmɪnəri/", "adj.", "初步的；预备的"),
    ("premise", "/ˈpremɪs/", "n.", "前提；假设"),
    ("premium", "/ˈpriːmiəm/", "adj./n.", "高级的；专业版；溢价"),
    ("prepare", "/prɪˈpeər/", "v.", "准备；预备"),
    ("presence", "/ˈprezns/", "n.", "存在；出席"),
    ("present", "/ˈpreznt/", "v./adj./n.", "呈现；当前的；礼物"),
    ("preserve", "/prɪˈzɜːrv/", "v.", "保留；保护；维持"),
    ("preset", "/ˈpriːset/", "n./v.", "预设；预置方案"),
    ("prevail", "/prɪˈveɪl/", "v.", "盛行；占上风"),
    ("prevent", "/prɪˈvent/", "v.", "防止；阻止"),
    ("preview", "/ˈpriːvjuː/", "n./v.", "预览；逐帧预览"),
    ("previous", "/ˈpriːviəs/", "adj.", "先前的；上一句"),
    ("primary", "/ˈpraɪməri/", "adj.", "主要的；首要的；主字幕"),
    ("primitive", "/ˈprɪmətɪv/", "adj./n.", "原始的；基本原语"),
    ("principle", "/ˈprɪnsəpl/", "n.", "原则；原理"),
    ("priority", "/praɪˈɒrəti/", "n.", "优先级；首要事务"),
    ("privacy", "/ˈprɪvəsi/", "n.", "隐私；私密性"),
    ("privilege", "/ˈprɪvəlɪdʒ/", "n.", "特权；系统权限"),
    ("probability", "/ˌprɒbəˈbɪləti/", "n.", "概率；可能性"),
    ("probe", "/prəʊb/", "v./n.", "探测；检测媒体流信息"),
    ("procedure", "/prəˈsiːdʒər/", "n.", "程序；步骤；流程"),
    ("proceed", "/prəˈsiːd/", "v.", "继续进行；前进"),
    ("process", "/ˈprəʊses/", "n./v.", "过程；进程；处理"),
    ("produce", "/prəˈdjuːs/", "v.", "生产；产生；制作"),
    ("profile", "/ˈprəʊfaɪl/", "n.", "配置档；档案；性能分析"),
    ("profound", "/prəˈfaʊnd/", "adj.", "深刻的；深远的"),
    ("progress", "/ˈprəʊɡres/", "n.", "进度；进展"),
    ("prohibit", "/prəˈhɪbɪt/", "v.", "禁止；阻止"),
    ("project", "/ˈprɒdʒekt/", "n./v.", "项目；投射；预测"),
    ("prominent", "/ˈprɒmɪnənt/", "adj.", "突出的；显著的"),
    ("promote", "/prəˈməʊt/", "v.", "促进；推广；晋升"),
    ("prompt", "/prɒmpt/", "n./v./adj.", "提示词；促使；及时的"),
    ("pronounce", "/prəˈnaʊns/", "v.", "发音；宣读"),
    ("proof", "/pruːf/", "n.", "证据；证明"),
    ("propagate", "/ˈprɒpəɡeɪt/", "v.", "传播；传递"),
    ("proper", "/ˈprɒpər/", "adj.", "适当的；正确的"),
    ("property", "/ˈprɒpərti/", "n.", "属性；性质；财产"),
    ("proportion", "/prəˈpɔːrʃn/", "n.", "比例；比重"),
    ("propose", "/prəˈpəʊz/", "v.", "提议；建议"),
    ("prospect", "/ˈprɒspekt/", "n.", "前景；展望"),
    ("protocol", "/ˈprəʊtəkɒl/", "n.", "协议（如 WebDAV/SMB）"),
    ("prototype", "/ˈprəʊtətaɪp/", "n.", "原型；样机"),
    ("provide", "/prəˈvaɪd/", "v.", "提供；供应"),
    ("proxy", "/ˈprɒksi/", "n.", "代理；流式代理服务"),
    ("publish", "/ˈpʌblɪʃ/", "v.", "发布；出版"),
    ("pulse", "/pʌls/", "n.", "脉冲；脉搏"),
    ("pure", "/pjʊər/", "adj.", "纯粹的；纯净的"),
    ("pursue", "/pərˈsjuː/", "v.", "追求；从事"),
    ("qualify", "/ˈkwɒlɪfaɪ/", "v.", "具备资格；限定"),
    ("quality", "/ˈkwɒləti/", "n.", "质量；画质；音质"),
    ("quantify", "/ˈkwɒntɪfaɪ/", "v.", "量化；定量"),
    ("quantize", "/ˈkwɒntaɪz/", "v.", "量化（模型压缩如 Q5/Q8）"),
    ("query", "/ˈkwɪəri/", "n./v.", "查询；检索"),
    ("queue", "/kjuː/", "n./v.", "队列；排队"),
    ("quota", "/ˈkwəʊtə/", "n.", "配额；限额"),
    ("quote", "/kwəʊt/", "v./n.", "引用；引语"),
    ("radical", "/ˈrædɪkl/", "adj.", "根本的；激进的"),
    ("random", "/ˈrændəm/", "adj.", "随机的；任意的"),
    ("range", "/reɪndʒ/", "n./v.", "范围；区间；HTTP 分段请求"),
    ("rapid", "/ˈræpɪd/", "adj.", "迅速的；快速的"),
    ("rare", "/reər/", "adj.", "稀有的；罕见的"),
    ("rate", "/reɪt/", "n./v.", "速率；码率；评分"),
    ("ratio", "/ˈreɪʃiəʊ/", "n.", "比率；宽高比"),
    ("rational", "/ˈræʃənl/", "adj.", "理性的；合理的"),
    ("raw", "/rɔː/", "adj.", "原始的；生肉（无字幕原片）"),
    ("react", "/riˈækt/", "v.", "反应；响应"),
    ("realistic", "/ˌrɪəˈlɪstɪk/", "adj.", "现实的；逼真的"),
    ("realize", "/ˈrɪəlaɪz/", "v.", "意识到；实现"),
    ("recall", "/rɪˈkɔːl/", "v./n.", "回忆；召回"),
    ("receive", "/rɪˈsiːv/", "v.", "接收；收到"),
    ("recognize", "/ˈrekəɡnaɪz/", "v.", "识别；认出；认可"),
    ("recommend", "/ˌrekəˈmend/", "v.", "推荐；建议"),
    ("reconcile", "/ˈrekənsaɪl/", "v.", "调和；使一致"),
    ("record", "/rɪˈkɔːrd/", "v./n.", "录制；记录"),
    ("recover", "/rɪˈkʌvər/", "v.", "恢复；找回"),
    ("recursive", "/rɪˈkɜːrsɪv/", "adj.", "递归的"),
    ("redact", "/rɪˈdækt/", "v.", "脱敏；遮盖敏感信息"),
    ("redirect", "/ˌriːdaɪˈrekt/", "v.", "重定向；跳转"),
    ("reduce", "/rɪˈdjuːs/", "v.", "减少；降低"),
    ("redundant", "/rɪˈdʌndənt/", "adj.", "冗余的；多余的"),
    ("refer", "/rɪˈfɜːr/", "v.", "参考；提及；指向"),
    ("reference", "/ˈrefrəns/", "n.", "参考；引用"),
    ("refine", "/rɪˈfaɪn/", "v.", "精炼；优化；打磨"),
    ("reflect", "/rɪˈflekt/", "v.", "反映；反射；反思"),
    ("reform", "/rɪˈfɔːrm/", "v./n.", "改革；改良"),
    ("refresh", "/rɪˈfreʃ/", "v.", "刷新；更新"),
    ("refuse", "/rɪˈfjuːz/", "v.", "拒绝"),
    ("regard", "/rɪˈɡɑːrd/", "v./n.", "视为；关于"),
    ("regardless", "/rɪˈɡɑːrdləs/", "adv.", "不管；无论"),
    ("region", "/ˈriːdʒən/", "n.", "区域；地区"),
    ("register", "/ˈredʒɪstər/", "v./n.", "注册；登记；寄存器"),
    ("regression", "/rɪˈɡreʃn/", "n.", "回归；退化"),
    ("regular", "/ˈreɡjələr/", "adj.", "常规的；定期的；正则的"),
    ("regulate", "/ˈreɡjuleɪt/", "v.", "调节；监管"),
    ("reinforce", "/ˌriːɪnˈfɔːrs/", "v.", "加强；强化"),
    ("reject", "/rɪˈdʒekt/", "v.", "拒绝；驳回"),
    ("relate", "/rɪˈleɪt/", "v.", "关联；涉及；叙述"),
    ("relative", "/ˈrelətɪv/", "adj.", "相对的；相关的"),
    ("release", "/rɪˈliːs/", "v./n.", "发布；释放"),
    ("relevant", "/ˈreləvənt/", "adj.", "相关的；切题的"),
    ("reliable", "/rɪˈlaɪəbl/", "adj.", "可靠的；稳健的"),
    ("relieve", "/rɪˈliːv/", "v.", "缓解；减轻"),
    ("reluctant", "/rɪˈlʌktənt/", "adj.", "不情愿的；勉强的"),
    ("rely", "/rɪˈlaɪ/", "v.", "依赖；依靠"),
    ("remain", "/rɪˈmeɪn/", "v.", "保持；剩余"),
    ("remark", "/rɪˈmɑːrk/", "n./v.", "评论；备注"),
    ("remarkable", "/rɪˈmɑːrkəbl/", "adj.", "非凡的；引人注目的"),
    ("remedy", "/ˈremədi/", "n./v.", "补救；修复"),
    ("remember", "/rɪˈmembər/", "v.", "记住；回想起"),
    ("remind", "/rɪˈmaɪnd/", "v.", "提醒"),
    ("remote", "/rɪˈməʊt/", "adj.", "远程的；远端的"),
    ("remove", "/rɪˈmuːv/", "v.", "移除；删除"),
    ("remux", "/riːˈmʌks/", "v./n.", "无损重封装（不重编码）"),
    ("render", "/ˈrendər/", "v.", "渲染；绘制；呈现"),
    ("renew", "/rɪˈnjuː/", "v.", "续期；更新"),
    ("repair", "/rɪˈpeər/", "v.", "修复；修理"),
    ("repeat", "/rɪˈpiːt/", "v.", "重复；复读"),
    ("replace", "/rɪˈpleɪs/", "v.", "替换；取代"),
    ("replica", "/ˈreplɪkə/", "n.", "副本；复制品"),
    ("report", "/rɪˈpɔːrt/", "v./n.", "报告；汇报"),
    ("represent", "/ˌreprɪˈzent/", "v.", "代表；表示"),
    ("reproduce", "/ˌriːprəˈdjuːs/", "v.", "复现；再现；复制"),
    ("request", "/rɪˈkwest/", "n./v.", "请求；要求"),
    ("require", "/rɪˈkwaɪər/", "v.", "需要；要求"),
    ("research", "/rɪˈsɜːrtʃ/", "n./v.", "研究；调研"),
    ("resemble", "/rɪˈzembl/", "v.", "类似于；像"),
    ("reserve", "/rɪˈzɜːrv/", "v./n.", "保留；预留"),
    ("reset", "/ˌriːˈset/", "v.", "重置；复位"),
    ("reside", "/rɪˈzaɪd/", "v.", "驻留；位于"),
    ("resilient", "/rɪˈzɪliənt/", "adj.", "有弹性的；抗故障的"),
    ("resist", "/rɪˈzɪst/", "v.", "抵抗；抗拒"),
    ("resolution", "/ˌrezəˈluːʃn/", "n.", "分辨率；清晰度；决心"),
    ("resolve", "/rɪˈzɒlv/", "v.", "解决；解析"),
    ("resonance", "/ˈrezənəns/", "n.", "共鸣；共振"),
    ("resource", "/rɪˈsɔːrs/", "n.", "资源；片源"),
    ("respect", "/rɪˈspekt/", "n./v.", "尊重；方面"),
    ("respond", "/rɪˈspɒnd/", "v.", "响应；回复"),
    ("responsible", "/rɪˈspɒnsəbl/", "adj.", "负责的；导致……的"),
    ("restore", "/rɪˈstɔːr/", "v.", "恢复；还原"),
    ("restrain", "/rɪˈstreɪn/", "v.", "抑制；约束"),
    ("restrict", "/rɪˈstrɪkt/", "v.", "限制；限定"),
    ("result", "/rɪˈzʌlt/", "n./v.", "结果；导致"),
    ("resume", "/rɪˈzjuːm/", "v.", "继续播放；断点续播；恢复"),
    ("retain", "/rɪˈteɪn/", "v.", "保留；保持"),
    ("retrieve", "/rɪˈtriːv/", "v.", "检索；取回"),
    ("reveal", "/rɪˈviːl/", "v.", "揭示；显示（盲听揭幕）"),
    ("revenue", "/ˈrevənjuː/", "n.", "营收；收入"),
    ("reverse", "/rɪˈvɜːrs/", "v./adj.", "反转；逆向"),
    ("review", "/rɪˈvjuː/", "v./n.", "复习；回顾；审查"),
    ("revise", "/rɪˈvaɪz/", "v.", "修订；修改"),
    ("revoke", "/rɪˈvəʊk/", "v.", "撤销；吊销"),
    ("revolution", "/ˌrevəˈluːʃn/", "n.", "革命；变革"),
    ("rhythm", "/ˈrɪðəm/", "n.", "节奏；韵律"),
    ("rigid", "/ˈrɪdʒɪd/", "adj.", "僵化的；严格的"),
    ("rigorous", "/ˈrɪɡərəs/", "adj.", "严谨的；严密的"),
    ("robust", "/rəʊˈbʌst/", "adj.", "健壮的；稳健的"),
    ("rotate", "/rəʊˈteɪt/", "v.", "旋转；轮换"),
    ("route", "/ruːt/", "n./v.", "路由；路径"),
    ("routine", "/ruːˈtiːn/", "n./adj.", "常规；例行程序"),
    ("runtime", "/ˈrʌntaɪm/", "n.", "运行时；片长"),
    ("sample", "/ˈsɑːmpl/", "n./v.", "样本；采样"),
    ("sandbox", "/ˈsændbɒks/", "n.", "沙盒；安全隔离环境"),
    ("saturate", "/ˈsætʃəreɪt/", "v.", "使饱和；饱和度"),
    ("scale", "/skeɪl/", "n./v.", "缩放；规模；比例"),
    ("scan", "/skæn/", "v./n.", "扫描；刮削扫描"),
    ("scarce", "/skeəs/", "adj.", "稀缺的；不足的"),
    ("scenario", "/səˈnɑːriəʊ/", "n.", "场景；情景"),
    ("scene", "/siːn/", "n.", "场景；镜头"),
    ("schedule", "/ˈʃedjuːl/", "n./v.", "计划；调度；排程"),
    ("schema", "/ˈskiːmə/", "n.", "模式；数据结构定义"),
    ("scheme", "/skiːm/", "n.", "方案；协议头"),
    ("scope", "/skəʊp/", "n.", "范围；作用域"),
    ("scrape", "/skreɪp/", "v.", "刮削（自动匹配封面与简介）"),
    ("screen", "/skriːn/", "n./v.", "屏幕；筛选；放映"),
    ("script", "/skrɪpt/", "n.", "脚本；剧本；字幕稿"),
    ("scroll", "/skrəʊl/", "v.", "滚动"),
    ("scrub", "/skrʌb/", "v.", "拖动进度条预览画面"),
    ("seamless", "/ˈsiːmləs/", "adj.", "无缝的；流畅衔接的"),
    ("season", "/ˈsiːzn/", "n.", "季（剧集分季）；季节"),
    ("secondary", "/ˈsekəndri/", "adj.", "次要的；第二字幕（译文）"),
    ("secret", "/ˈsiːkrət/", "n./adj.", "密钥；秘密"),
    ("section", "/ˈsekʃn/", "n.", "部分；章节；片段"),
    ("secure", "/sɪˈkjʊər/", "adj./v.", "安全的；保障"),
    ("seek", "/siːk/", "v.", "跳转进度；寻找"),
    ("segment", "/ˈseɡmənt/", "n./v.", "片段；分段；切分"),
    ("select", "/sɪˈlekt/", "v.", "选择；划选"),
    ("semantic", "/sɪˈmæntɪk/", "adj.", "语义的"),
    ("sensitive", "/ˈsensətɪv/", "adj.", "敏感的；灵敏的"),
    ("sentence", "/ˈsentəns/", "n.", "句子；原句"),
    ("separate", "/ˈseprət/", "v./adj.", "分离；分开的"),
    ("sequence", "/ˈsiːkwəns/", "n.", "序列；顺序；镜头段落"),
    ("series", "/ˈsɪəriːz/", "n.", "剧集；系列"),
    ("server", "/ˈsɜːrvər/", "n.", "服务器；服务端"),
    ("session", "/ˈseʃn/", "n.", "会话；一次播放/学习过程"),
    ("severe", "/sɪˈvɪər/", "adj.", "严重的；严厉的"),
    ("shader", "/ˈʃeɪdər/", "n.", "着色器（GPU 画质增强程序）"),
    ("shadow", "/ˈʃædəʊ/", "n./v.", "阴影；跟读（Shadowing）"),
    ("sharp", "/ʃɑːrp/", "adj.", "锐利的；清晰的"),
    ("sharpen", "/ˈʃɑːrpən/", "v.", "锐化（提升画面清晰度）"),
    ("shift", "/ʃɪft/", "v./n.", "移动；时间偏移；转变"),
    ("shortcut", "/ˈʃɔːrtkʌt/", "n.", "快捷键；捷径"),
    ("shrink", "/ʃrɪŋk/", "v.", "缩小；收缩"),
    ("shuffle", "/ˈʃʌfl/", "v.", "随机播放；打乱"),
    ("sidecar", "/ˈsaɪdkɑːr/", "n.", "侧车文件（同目录外挂字幕/NFO）"),
    ("signal", "/ˈsɪɡnəl/", "n.", "信号"),
    ("signature", "/ˈsɪɡnətʃər/", "n.", "签名；数字签名"),
    ("significant", "/sɪɡˈnɪfɪkənt/", "adj.", "显著的；重要的"),
    ("silent", "/ˈsaɪlənt/", "adj.", "静音的；无声的"),
    ("similar", "/ˈsɪmələr/", "adj.", "相似的；类似的"),
    ("simplify", "/ˈsɪmplɪfaɪ/", "v.", "简化"),
    ("simulate", "/ˈsɪmjuleɪt/", "v.", "模拟；仿真"),
    ("simultaneous", "/ˌsɪmlˈteɪniəs/", "adj.", "同时的；同步的"),
    ("sketch", "/sketʃ/", "n./v.", "草图；简述"),
    ("skip", "/skɪp/", "v.", "跳过"),
    ("slice", "/slaɪs/", "n./v.", "切片；分片"),
    ("slide", "/slaɪd/", "v./n.", "滑动；幻灯片"),
    ("slight", "/slaɪt/", "adj.", "轻微的；略微的"),
    ("slot", "/slɒt/", "n.", "插槽；时间槽"),
    ("smooth", "/smuːð/", "adj./v.", "平滑的；流畅的"),
    ("snap", "/snæp/", "v.", "吸附；快速截取"),
    ("snapshot", "/ˈsnæpʃɒt/", "n.", "快照；截帧"),
    ("snippet", "/ˈsnɪpɪt/", "n.", "片段；摘录"),
    ("software", "/ˈsɒftweər/", "n.", "软件"),
    ("solid", "/ˈsɒlɪd/", "adj.", "稳固的；纯色的；扎实的"),
    ("solution", "/səˈluːʃn/", "n.", "解决方案"),
    ("sophisticated", "/səˈfɪstɪkeɪtɪd/", "adj.", "精密的；老练的；复杂的"),
    ("sort", "/sɔːrt/", "v./n.", "排序；种类"),
    ("source", "/sɔːrs/", "n.", "片源；来源；媒体源"),
    ("span", "/spæn/", "n./v.", "跨度；时间段"),
    ("spatial", "/ˈspeɪʃl/", "adj.", "空间的；空间音频"),
    ("specific", "/spəˈsɪfɪk/", "adj.", "具体的；特定的"),
    ("specify", "/ˈspesɪfaɪ/", "v.", "指定；明确说明"),
    ("spectrum", "/ˈspektrəm/", "n.", "频谱（音频频谱可视化）"),
    ("speech", "/spiːtʃ/", "n.", "语音；演讲；台词"),
    ("speed", "/spiːd/", "n.", "速度；倍速"),
    ("splice", "/splaɪs/", "v.", "拼接；剪接"),
    ("split", "/splɪt/", "v.", "分割；分屏对比"),
    ("spontaneous", "/spɒnˈteɪniəs/", "adj.", "自发的；自然的"),
    ("stable", "/ˈsteɪbl/", "adj.", "稳定的"),
    ("stack", "/stæk/", "n.", "堆栈；技术栈"),
    ("stage", "/steɪdʒ/", "n.", "阶段；舞台"),
    ("standard", "/ˈstændərd/", "n./adj.", "标准；标准的"),
    ("static", "/ˈstætɪk/", "adj.", "静态的"),
    ("status", "/ˈsteɪtəs/", "n.", "状态"),
    ("steady", "/ˈstedi/", "adj.", "稳定的；平稳的"),
    ("stereo", "/ˈsteriəʊ/", "n./adj.", "立体声"),
    ("stitch", "/stɪtʃ/", "v.", "拼接"),
    ("storage", "/ˈstɔːrɪdʒ/", "n.", "存储；云存储"),
    ("strategy", "/ˈstrætədʒi/", "n.", "策略；战略"),
    ("stream", "/striːm/", "n./v.", "流媒体；流式播放"),
    ("strict", "/strɪkt/", "adj.", "严格的"),
    ("stride", "/straɪd/", "n.", "步长；跨步"),
    ("strike", "/straɪk/", "v./n.", "击中；罢工；引人注目"),
    ("strip", "/strɪp/", "v./n.", "剥离；条带"),
    ("strive", "/straɪv/", "v.", "努力；力争"),
    ("structure", "/ˈstrʌktʃər/", "n.", "结构；构造"),
    ("studio", "/ˈstjuːdiəʊ/", "n.", "工作室；演播室"),
    ("style", "/staɪl/", "n.", "样式；风格"),
    ("subject", "/ˈsʌbdʒɪkt/", "n.", "主题；学科；主体"),
    ("submit", "/səbˈmɪt/", "v.", "提交；递交"),
    ("subscribe", "/səbˈskraɪb/", "v.", "订阅"),
    ("subsequent", "/ˈsʌbsɪkwənt/", "adj.", "随后的；后来的"),
    ("substantial", "/səbˈstænʃl/", "adj.", "大量的；实质性的"),
    ("substitute", "/ˈsʌbstɪtjuːt/", "v./n.", "替代；替代品"),
    ("subtitle", "/ˈsʌbtaɪtl/", "n.", "字幕"),
    ("subtle", "/ˈsʌtl/", "adj.", "微妙的；细腻的"),
    ("subtract", "/səbˈtrækt/", "v.", "减去"),
    ("succeed", "/səkˈsiːd/", "v.", "成功；接替"),
    ("sufficient", "/səˈfɪʃnt/", "adj.", "充分的；足够的"),
    ("suggest", "/səˈdʒest/", "v.", "建议；暗示"),
    ("summary", "/ˈsʌməri/", "n.", "摘要；总结"),
    ("super", "/ˈsuːpər/", "adj.", "超级的；超分辨率"),
    ("supplement", "/ˈsʌplɪmənt/", "n./v.", "补充；增补"),
    ("supply", "/səˈplaɪ/", "v./n.", "供应；提供"),
    ("support", "/səˈpɔːrt/", "v./n.", "支持；兼容"),
    ("suppose", "/səˈpəʊz/", "v.", "假定；认为"),
    ("suppress", "/səˈpres/", "v.", "抑制；降噪抑制"),
    ("surface", "/ˈsɜːrfɪs/", "n.", "表面；画面层"),
    ("surge", "/sɜːrdʒ/", "v./n.", "激增；涌动"),
    ("surpass", "/sərˈpɑːs/", "v.", "超越；胜过"),
    ("surround", "/səˈraʊnd/", "v.", "环绕（如环绕声）"),
    ("survey", "/ˈsɜːrveɪ/", "n./v.", "调查；概览"),
    ("survive", "/sərˈvaɪv/", "v.", "幸存；存活"),
    ("suspend", "/səˈspend/", "v.", "暂停；挂起"),
    ("sustain", "/səˈsteɪn/", "v.", "维持；持续"),
    ("swap", "/swɒp/", "v.", "交换；切换"),
    ("swift", "/swɪft/", "adj.", "迅速的；敏捷的"),
    ("switch", "/swɪtʃ/", "v./n.", "切换；开关"),
    ("symbol", "/ˈsɪmbl/", "n.", "符号；象征"),
    ("symmetry", "/ˈsɪmətri/", "n.", "对称"),
    ("sync", "/sɪŋk/", "v./n.", "同步（音画/字幕同步）"),
    ("synchronize", "/ˈsɪŋkrənaɪz/", "v.", "同步；使同时发生"),
    ("syntax", "/ˈsɪntæks/", "n.", "语法；句法"),
    ("synthesis", "/ˈsɪnθəsɪs/", "n.", "合成；综合"),
    ("system", "/ˈsɪstəm/", "n.", "系统；体系"),
    ("tackle", "/ˈtækl/", "v.", "处理；解决（难题）"),
    ("tactic", "/ˈtæktɪk/", "n.", "策略；战术"),
    ("tag", "/tæɡ/", "n./v.", "标签；标记"),
    ("tailor", "/ˈteɪlər/", "v.", "定制；量身打造"),
    ("tangible", "/ˈtændʒəbl/", "adj.", "有形的；切实的"),
    ("target", "/ˈtɑːrɡɪt/", "n./v.", "目标；目标语言"),
    ("task", "/tɑːsk/", "n.", "任务"),
    ("technique", "/tekˈniːk/", "n.", "技术；技巧"),
    ("technology", "/tekˈnɒlədʒi/", "n.", "科技；技术"),
    ("telemetry", "/təˈlemətri/", "n.", "遥测；运行指标"),
    ("temperature", "/ˈtemprətʃər/", "n.", "温度；画面色温"),
    ("template", "/ˈtempleɪt/", "n.", "模板"),
    ("tempo", "/ˈtempəʊ/", "n.", "节拍；语速；速度"),
    ("temporary", "/ˈtemprəri/", "adj.", "临时的；暂时的"),
    ("tend", "/tend/", "v.", "倾向于；趋向"),
    ("tension", "/ˈtenʃn/", "n.", "紧张；张力"),
    ("term", "/tɜːrm/", "n.", "术语；条款；学期"),
    ("terminal", "/ˈtɜːrmɪnl/", "n.", "终端"),
    ("terminate", "/ˈtɜːrmɪneɪt/", "v.", "终止；结束"),
    ("texture", "/ˈtekstʃər/", "n.", "纹理；质感"),
    ("theme", "/θiːm/", "n.", "主题；配色主题"),
    ("theory", "/ˈθɪəri/", "n.", "理论；原理"),
    ("thermal", "/ˈθɜːrml/", "adj.", "热的；散热的"),
    ("thorough", "/ˈθʌrə/", "adj.", "彻底的；详尽的"),
    ("thread", "/θred/", "n.", "线程；线索"),
    ("threshold", "/ˈθreʃhəʊld/", "n.", "阈值；门槛"),
    ("thrive", "/θraɪv/", "v.", "繁荣；茁壮成长"),
    ("throttle", "/ˈθrɒtl/", "v.", "节流；限速"),
    ("throughput", "/ˈθruːpʊt/", "n.", "吞吐量"),
    ("thumbnail", "/ˈθʌmneɪl/", "n.", "缩略图；进度条预览帧"),
    ("tier", "/tɪər/", "n.", "等级；套餐档位"),
    ("timeline", "/ˈtaɪmlaɪn/", "n.", "时间轴；进度条"),
    ("timestamp", "/ˈtaɪmstæmp/", "n.", "时间戳"),
    ("tiny", "/ˈtaɪni/", "adj.", "微小的；轻量模型"),
    ("title", "/ˈtaɪtl/", "n.", "标题；片名"),
    ("toggle", "/ˈtɒɡl/", "v./n.", "切换；开关"),
    ("token", "/ˈtəʊkən/", "n.", "令牌；词元"),
    ("tolerance", "/ˈtɒlərəns/", "n.", "容差；容忍度"),
    ("tone", "/təʊn/", "n.", "色调；语气；音色"),
    ("toolbar", "/ˈtuːlbɑːr/", "n.", "工具栏"),
    ("topic", "/ˈtɒpɪk/", "n.", "话题；主题"),
    ("trace", "/treɪs/", "v./n.", "追踪；痕迹"),
    ("track", "/træk/", "n./v.", "音轨；字幕轨；追踪"),
    ("tradeoff", "/ˈtreɪdɒf/", "n.", "权衡；取舍"),
    ("tradition", "/trəˈdɪʃn/", "n.", "传统"),
    ("traffic", "/ˈtræfɪk/", "n.", "流量；交通"),
    ("trait", "/treɪt/", "n.", "特征；特质"),
    ("trajectory", "/trəˈdʒektəri/", "n.", "轨迹；发展路径"),
    ("transaction", "/trænˈzækʃn/", "n.", "事务；交易"),
    ("transcode", "/trænzˈkəʊd/", "v.", "转码（转换音视频编码）"),
    ("transcribe", "/trænˈskraɪb/", "v.", "转录（语音转文字/字幕）"),
    ("transcript", "/ˈtrænskrɪpt/", "n.", "文字稿；转录文本"),
    ("transfer", "/trænsˈfɜːr/", "v./n.", "传输；转移"),
    ("transform", "/trænsˈfɔːrm/", "v.", "变换；转换"),
    ("transient", "/ˈtrænziənt/", "adj.", "短暂的；瞬态的"),
    ("transition", "/trænˈzɪʃn/", "n.", "过渡；转场"),
    ("translate", "/trænzˈleɪt/", "v.", "翻译；转化"),
    ("transmit", "/trænzˈmɪt/", "v.", "传输；发送"),
    ("transparent", "/trænsˈpærənt/", "adj.", "透明的；清晰的"),
    ("transport", "/ˈtrænspɔːrt/", "n./v.", "传输；播控栏"),
    ("traverse", "/trəˈvɜːrs/", "v.", "遍历；穿越"),
    ("trend", "/trend/", "n.", "趋势；潮流"),
    ("trial", "/ˈtraɪəl/", "n.", "试用；试验"),
    ("trigger", "/ˈtrɪɡər/", "v./n.", "触发；触发器"),
    ("trim", "/trɪm/", "v.", "裁剪；修剪"),
    ("trivial", "/ˈtrɪviəl/", "adj.", "微不足道的；琐碎的"),
    ("troubleshoot", "/ˈtrʌblʃuːt/", "v.", "排查故障"),
    ("trust", "/trʌst/", "n./v.", "信任；信赖"),
    ("tune", "/tjuːn/", "v./n.", "调优；微调；曲调"),
    ("turbo", "/ˈtɜːrbəʊ/", "n./adj.", "极速版（如 Whisper Large-v3-Turbo）"),
    ("tutorial", "/tjuːˈtɔːriəl/", "n.", "教程；教学视频"),
    ("typical", "/ˈtɪpɪkl/", "adj.", "典型的；代表性的"),
    ("ubiquitous", "/juːˈbɪkwɪtəs/", "adj.", "无处不在的"),
    ("ultimate", "/ˈʌltɪmət/", "adj.", "终极的；最终的"),
    ("unanimous", "/juːˈnænɪməs/", "adj.", "一致同意的"),
    ("undergo", "/ˌʌndərˈɡəʊ/", "v.", "经历；经受"),
    ("underline", "/ˌʌndərˈlaɪn/", "v.", "强调；加下划线"),
    ("underlying", "/ˌʌndərˈlaɪɪŋ/", "adj.", "底层的；根本的"),
    ("undertake", "/ˌʌndərˈteɪk/", "v.", "承担；着手进行"),
    ("unfold", "/ʌnˈfəʊld/", "v.", "展开；呈现"),
    ("unified", "/ˈjuːnɪfaɪd/", "adj.", "统一的"),
    ("uniform", "/ˈjuːnɪfɔːrm/", "adj.", "均匀的；统一的"),
    ("unique", "/juːˈniːk/", "adj.", "唯一的；独特的"),
    ("unit", "/ˈjuːnɪt/", "n.", "单元；单位"),
    ("universal", "/ˌjuːnɪˈvɜːrsl/", "adj.", "通用的；全能的；全格式的"),
    ("unlock", "/ʌnˈlɒk/", "v.", "解锁"),
    ("unprecedented", "/ʌnˈpresɪdentɪd/", "adj.", "史无前例的"),
    ("update", "/ʌpˈdeɪt/", "v./n.", "更新；升级"),
    ("upgrade", "/ʌpˈɡreɪd/", "v./n.", "升级；进阶"),
    ("upload", "/ʌpˈləʊd/", "v./n.", "上传"),
    ("upscale", "/ˈʌpskeɪl/", "v.", "超分放大（提升低清画面）"),
    ("urgent", "/ˈɜːrdʒənt/", "adj.", "紧急的；迫切的"),
    ("usage", "/ˈjuːsɪdʒ/", "n.", "用法；使用量"),
    ("utility", "/juːˈtɪləti/", "n.", "实用工具；效用"),
    ("utilize", "/ˈjuːtəlaɪz/", "v.", "利用；使用"),
    ("utterance", "/ˈʌtərəns/", "n.", "话语；一句话语音段"),
    ("vague", "/veɪɡ/", "adj.", "模糊的；含糊的"),
    ("valid", "/ˈvælɪd/", "adj.", "有效的；合法的"),
    ("validate", "/ˈvælɪdeɪt/", "v.", "验证；校验"),
    ("valuable", "/ˈvæljuəbl/", "adj.", "有价值的；宝贵的"),
    ("variable", "/ˈveəriəbl/", "n./adj.", "变量；可变的"),
    ("variant", "/ˈveəriənt/", "n.", "变体；版本"),
    ("variety", "/vəˈraɪəti/", "n.", "多样性；种类"),
    ("various", "/ˈveəriəs/", "adj.", "各种各样的"),
    ("vast", "/vɑːst/", "adj.", "广阔的；庞大的"),
    ("vector", "/ˈvektər/", "n.", "矢量；向量"),
    ("velocity", "/vəˈlɒsəti/", "n.", "速度；速率"),
    ("vendor", "/ˈvendər/", "n.", "供应商；厂商"),
    ("verify", "/ˈverɪfaɪ/", "v.", "核验；验证"),
    ("versatile", "/ˈvɜːrsətaɪl/", "adj.", "多功能的；全能的"),
    ("version", "/ˈvɜːrʃn/", "n.", "版本"),
    ("vertical", "/ˈvɜːrtɪkl/", "adj.", "垂直的；纵向的"),
    ("viable", "/ˈvaɪəbl/", "adj.", "可行的；切实可行的"),
    ("vibrant", "/ˈvaɪbrənt/", "adj.", "鲜艳的；充满活力的"),
    ("video", "/ˈvɪdiəʊ/", "n.", "视频；影像"),
    ("viewport", "/ˈvjuːpɔːrt/", "n.", "视口；画面窗口"),
    ("virtual", "/ˈvɜːrtʃuəl/", "adj.", "虚拟的"),
    ("visible", "/ˈvɪzəbl/", "adj.", "可见的；明显的"),
    ("vision", "/ˈvɪʒn/", "n.", "视觉；愿景；杜比视界"),
    ("visual", "/ˈvɪʒuəl/", "adj.", "视觉的；画面的"),
    ("vital", "/ˈvaɪtl/", "adj.", "至关重要的"),
    ("vivid", "/ˈvɪvɪd/", "adj.", "生动的；鲜明的"),
    ("vocabulary", "/vəˈkæbjələri/", "n.", "词汇；生词本"),
    ("vocal", "/ˈvəʊkl/", "adj./n.", "人声的；声乐"),
    ("voice", "/vɔɪs/", "n.", "声音；人声；语态"),
    ("volatile", "/ˈvɒlətaɪl/", "adj.", "易变的；不稳定的"),
    ("volume", "/ˈvɒljuːm/", "n.", "音量；卷；存储卷"),
    ("voluntary", "/ˈvɒləntri/", "adj.", "自愿的；主动的"),
    ("vulnerable", "/ˈvʌlnərəbl/", "adj.", "脆弱的；易受攻击的"),
    ("waveform", "/ˈweɪvfɔːrm/", "n.", "音频波形"),
    ("weight", "/weɪt/", "n.", "权重；字重；重量"),
    ("whisper", "/ˈwɪspər/", "v./n.", "低语；Whisper 语音识别模型"),
    ("widespread", "/ˈwaɪdspred/", "adj.", "广泛的；普遍的"),
    ("width", "/wɪdθ/", "n.", "宽度"),
    ("wireless", "/ˈwaɪələs/", "adj.", "无线的"),
    ("wisdom", "/ˈwɪzdəm/", "n.", "智慧"),
    ("withdraw", "/wɪðˈdrɔː/", "v.", "撤回；退出"),
    ("withstand", "/wɪðˈstænd/", "v.", "经受；承受"),
    ("witness", "/ˈwɪtnəs/", "v./n.", "目击；见证"),
    ("workflow", "/ˈwɜːrkfləʊ/", "n.", "工作流；流程"),
    ("workspace", "/ˈwɜːrkspeɪs/", "n.", "工作区"),
    ("worthwhile", "/ˌwɜːrθˈwaɪl/", "adj.", "值得的"),
    ("wrap", "/ræp/", "v.", "换行；封装"),
    ("yield", "/jiːld/", "v./n.", "产生；产出；让步"),
    ("zone", "/zəʊn/", "n.", "区域；地带"),
    ("zoom", "/zuːm/", "v./n.", "缩放；画面放大"),
];

/// Looks up a word instantaneously offline using the embedded core lexicon + English lemmatizer,
/// optionally overlaid with user-supplied custom dictionary entries.
pub fn lookup_word_offline(
    query: &str,
    custom_dict: Option<&HashMap<String, WordLookupResult>>,
) -> WordLookupResult {
    let clean_query = query
        .trim()
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '\'')
        .to_string();
    let candidates = lemmatize_english_word(&clean_query);

    if let Some(custom) = custom_dict {
        for cand in &candidates {
            if let Some(hit) = custom.get(cand) {
                let mut res = hit.clone();
                res.query = clean_query;
                res.found = true;
                return res;
            }
        }
    }

    for cand in &candidates {
        if let Ok(idx) = OFFLINE_CORE_DICT.binary_search_by_key(&cand.as_str(), |e| e.0) {
            let (lemma, phonetic, pos, meaning_zh) = OFFLINE_CORE_DICT[idx];
            return WordLookupResult {
                query: clean_query,
                lemma: lemma.to_string(),
                phonetic: phonetic.to_string(),
                pos: pos.to_string(),
                meaning_zh: meaning_zh.to_string(),
                example_en: String::new(),
                source: "PinShot 离线精听词典".to_string(),
                found: true,
            };
        }
    }

    // Fallback linear scan in case an added word wasn't strictly sorted
    for cand in &candidates {
        if let Some((lemma, phonetic, pos, meaning_zh)) =
            OFFLINE_CORE_DICT.iter().find(|e| e.0 == cand.as_str())
        {
            return WordLookupResult {
                query: clean_query,
                lemma: (*lemma).to_string(),
                phonetic: (*phonetic).to_string(),
                pos: (*pos).to_string(),
                meaning_zh: (*meaning_zh).to_string(),
                example_en: String::new(),
                source: "PinShot 离线精听词典".to_string(),
                found: true,
            };
        }
    }

    WordLookupResult {
        query: clean_query.clone(),
        lemma: candidates.last().cloned().unwrap_or(clean_query),
        phonetic: String::new(),
        pos: String::new(),
        meaning_zh: "离线核心词典未收录该词，可点击「AI 语境精讲」结合当前台词释义".to_string(),
        example_en: String::new(),
        source: "离线词典".to_string(),
        found: false,
    }
}

/// Exports saved listening vocabulary cards to Anki-importable TSV (`Front\tBack\tContext\tTags`).
pub fn export_vocab_anki_tsv(items: &[VocabCardItem]) -> String {
    let mut out = String::new();
    for item in items {
        let esc = |s: &str| s.replace(['\t', '\r', '\n'], " ").trim().to_string();
        let front = if item.phonetic.is_empty() {
            esc(&item.word)
        } else {
            format!("{} {}", esc(&item.word), esc(&item.phonetic))
        };
        let back = if item.pos.is_empty() {
            esc(&item.meaning_zh)
        } else {
            format!("{} {}", esc(&item.pos), esc(&item.meaning_zh))
        };
        let ctx = format!(
            "{} | {} ({} @ {})",
            esc(&item.context_sentence),
            esc(&item.context_translation),
            esc(&item.media_title),
            format_srt_ms(item.timestamp_ms)
        );
        out.push_str(&format!("{front}\t{back}\t{ctx}\tPinShot_Study\n"));
    }
    out
}

/// Exports saved vocabulary cards to a clean Markdown study notebook.
pub fn export_vocab_markdown(items: &[VocabCardItem]) -> String {
    let mut out = String::from("# PinShot 精听生词本\n\n");
    for (idx, item) in items.iter().enumerate() {
        out.push_str(&format!(
            "## {}. {} `{}` ({})\n- **释义**：{}\n",
            idx + 1,
            item.word,
            item.phonetic,
            if item.pos.is_empty() { "vocab" } else { &item.pos },
            item.meaning_zh
        ));
        if !item.context_sentence.is_empty() {
            out.push_str(&format!("- **原句**：{}\n", item.context_sentence));
        }
        if !item.context_translation.is_empty() {
            out.push_str(&format!("- **译文**：{}\n", item.context_translation));
        }
        if !item.media_title.is_empty() {
            out.push_str(&format!(
                "- **来源**：{} (`{}`)\n",
                item.media_title,
                format_srt_ms(item.timestamp_ms)
            ));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bilingual_srt_ass_and_lrc_cleanly() {
        let srt = "1\n00:00:01,200 --> 00:00:04,500\nWe need to synchronize the pipeline.\n我们需要同步这条管线。\n\n2\n00:00:05,000 --> 00:00:07,800\n<i>Audio fidelity matters.</i>\n";
        let doc = parse_subtitle_text(srt, "srt");
        assert_eq!(doc.format, "srt");
        assert_eq!(doc.cues.len(), 2);
        assert_eq!(doc.cues[0].start_ms, 1200);
        assert_eq!(doc.cues[0].end_ms, 4500);
        assert_eq!(doc.cues[0].primary_text, "We need to synchronize the pipeline.");
        assert_eq!(doc.cues[0].secondary_text, "我们需要同步这条管线。");
        assert_eq!(doc.cues[1].primary_text, "Audio fidelity matters.");

        let ass = "[Script Info]\nTitle: Demo\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, OutlineColour, Alignment, MarginV, Bold, Italic\nStyle: Default,LXGW WenKai,48,&H00FFFFFF,&H00000000,2,30,-1,0\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:02.50,0:00:05.00,Default,Host,0,0,0,,{\\an8\\fnFira Code}Hello world\\N你好世界\n";
        let ass_doc = parse_subtitle_text(ass, "ass");
        assert_eq!(ass_doc.format, "ass");
        assert_eq!(ass_doc.styles.len(), 1);
        assert_eq!(ass_doc.styles[0].font_name, "LXGW WenKai");
        assert!(ass_doc.referenced_fonts.contains(&"LXGW WenKai".to_string()));
        assert!(ass_doc.referenced_fonts.contains(&"Fira Code".to_string()));
        assert_eq!(ass_doc.cues[0].alignment, 8);
        assert_eq!(ass_doc.cues[0].primary_text, "Hello world");
        assert_eq!(ass_doc.cues[0].secondary_text, "你好世界");

        let lrc = "[00:12.50]Hello from the other side\n[00:12.50]来自彼岸的问候\n[00:16.00]Next lyric line\n";
        let lrc_doc = parse_subtitle_text(lrc, "lrc");
        assert_eq!(lrc_doc.cues.len(), 2);
        assert_eq!(lrc_doc.cues[0].primary_text, "Hello from the other side");
        assert_eq!(lrc_doc.cues[0].secondary_text, "来自彼岸的问候");
        assert_eq!(lrc_doc.cues[0].end_ms, 16000);
    }

    #[test]
    fn merges_whisper_chunks_and_exports_bilingual_formats() {
        let chunk1 = vec![BilingualSubtitleCue {
            id: "1".into(),
            start_ms: 500,
            end_ms: 3500,
            primary_text: "Welcome to the lecture.".into(),
            secondary_text: "欢迎来到本节讲座。".into(),
            ..Default::default()
        }];
        let chunk2 = vec![
            BilingualSubtitleCue {
                id: "dup".into(),
                start_ms: 0,
                end_ms: 2000,
                primary_text: "Welcome to the lecture.".into(),
                ..Default::default()
            },
            BilingualSubtitleCue {
                id: "2".into(),
                start_ms: 2200,
                end_ms: 5500,
                primary_text: "Today we cover neural speech recognition.".into(),
                secondary_text: "今天我们讲解神经语音识别。".into(),
                ..Default::default()
            },
        ];
        let merged = merge_whisper_chunk_cues(&chunk1, &chunk2, 1000);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[1].start_ms, 3200);

        let srt_out = export_bilingual_srt(&merged);
        assert!(srt_out.contains("00:00:00,500 --> 00:00:03,500"));
        assert!(srt_out.contains("欢迎来到本节讲座。"));

        let ass_out = export_bilingual_ass(&merged, "Noto Sans SC");
        assert!(ass_out.contains("Style: Primary,Noto Sans SC"));
        assert!(ass_out.contains("Dialogue: 0,0:00:03.20,0:00:06.50,Primary"));

        let lrc_out = export_bilingual_lrc(&merged);
        assert!(lrc_out.contains("[00:00.50]Welcome to the lecture."));
        assert!(lrc_out.contains("[00:00.50]欢迎来到本节讲座。"));
        assert!(lrc_out.contains("[00:03.20]Today we cover neural speech recognition."));
    }

    #[test]
    fn offline_dictionary_lemmatizes_and_exports_anki_cards() {
        let hit1 = lookup_word_offline("synchronizing", None);
        assert!(hit1.found);
        assert_eq!(hit1.lemma, "synchronize");
        assert!(hit1.meaning_zh.contains("同步"));

        let hit2 = lookup_word_offline("transcribed!", None);
        assert!(hit2.found);
        assert_eq!(hit2.lemma, "transcribe");

        let hit3 = lookup_word_offline("analyses", None);
        assert!(hit3.found);
        assert_eq!(hit3.lemma, "analysis");

        let cards = vec![VocabCardItem {
            id: "v1".into(),
            word: "synchronize".into(),
            lemma: "synchronize".into(),
            phonetic: hit1.phonetic.clone(),
            pos: hit1.pos.clone(),
            meaning_zh: hit1.meaning_zh.clone(),
            context_sentence: "We synchronize subtitles in real time.".into(),
            context_translation: "我们实时同步字幕。".into(),
            media_title: "CS50 Lecture 1".into(),
            media_path: "/videos/cs50.mp4".into(),
            timestamp_ms: 65000,
            created_at: 1700000000,
            review_count: 1,
            mastered: false,
        }];
        let tsv = export_vocab_anki_tsv(&cards);
        assert!(tsv.contains("synchronize"));
        assert!(tsv.contains("00:01:05,000"));
        let md = export_vocab_markdown(&cards);
        assert!(md.contains("# PinShot 精听生词本"));
    }
}
