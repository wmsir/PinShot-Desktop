//! BYO-endpoint in-place screen translation (Local Ollama / OpenAI-compatible / DeepL)
//! and rendered translated-image Pin/Clipboard helpers.

use crate::commands::capture::{
    extract_raw_ipc_bytes, parse_framed_binary_payload, save_frame_with_policy,
};
use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    normalize_chinese_script_for_target, parse_chinese_script_target, ChineseScriptTarget,
    OcrTextBlock, ProFeatureKey, ScreenTranslationResult, TranslatedBlockItem, TranslationConfig,
    TranslationProvider, APP_VERSION,
};
use pinshot_platform::{copy_rgba_to_clipboard, decode_image_bytes};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

const MAX_TRANSLATE_BLOCKS: usize = 80;
const MAX_TRANSLATE_BLOCK_CHARS: usize = 2_000;
const MAX_TRANSLATE_TOTAL_BYTES: usize = 64 * 1024;

fn is_disallowed_remote_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let oct = v4.octets();
            let is_cgnat = oct[0] == 100 && (oct[1] & 0b1100_0000) == 64;
            v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || is_cgnat
        }
        std::net::IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_disallowed_remote_ip(std::net::IpAddr::V4(v4));
            }
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

/// Allows HTTPS endpoints (blocking link-local/metadata/loopback IP literals) and plain HTTP
/// strictly on local loopback (`127.0.0.1`, `localhost`, `[::1]`) for local Ollama / LM Studio / vLLM.
/// Uses strict URL parsing to reject prefix spoofing (`http://localhost.evil.com`, `http://localhost@evil.com`).
pub fn is_safe_translation_endpoint(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return false;
    }
    let Ok(parsed) = reqwest::Url::parse(trimmed) else {
        return false;
    };
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    match parsed.scheme() {
        "https" => {
            let Some(host) = parsed.host_str() else {
                return false;
            };
            let lower = host.to_ascii_lowercase();
            if lower.is_empty() || lower == "localhost" || lower.ends_with(".localhost") {
                return false;
            }
            if let Ok(ip) = lower.trim_matches(['[', ']']).parse::<std::net::IpAddr>() {
                return !is_disallowed_remote_ip(ip);
            }
            true
        }
        "http" => matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")),
        _ => false,
    }
}

fn urls_share_origin_strict(a_raw: &str, b_raw: &str) -> bool {
    let (Ok(a), Ok(b)) = (
        reqwest::Url::parse(a_raw.trim()),
        reqwest::Url::parse(b_raw.trim()),
    ) else {
        return false;
    };
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

fn scrub_secret_snippet(raw: &str, secret: &str) -> String {
    let snippet: String = raw.chars().take(180).collect();
    let trimmed_secret = secret.trim();
    if !trimmed_secret.is_empty() && trimmed_secret.len() >= 4 {
        snippet.replace(trimmed_secret, "[REDACTED]")
    } else {
        snippet
    }
}

fn is_loopback_http(endpoint: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(endpoint.trim()) else {
        return false;
    };
    parsed.scheme() == "http"
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
}

fn build_openai_chat_url(endpoint: &str) -> String {
    let base = endpoint.trim().trim_end_matches('/');
    if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    }
}

fn map_deepl_target_lang(lang: &str) -> &'static str {
    match lang.trim().to_ascii_lowercase().as_str() {
        "zh" | "zh-cn" | "zh-hans" => "ZH-HANS",
        "zh-tw" | "zh-hk" | "zh-hant" => "ZH-HANT",
        "en" | "en-us" => "EN-US",
        "en-gb" => "EN-GB",
        "ja" | "jp" => "JA",
        "ko" | "kr" => "KO",
        "de" => "DE",
        "fr" => "FR",
        "es" => "ES",
        _ => "ZH-HANS",
    }
}

fn target_lang_human_label(lang: &str) -> &'static str {
    match lang.trim().to_ascii_lowercase().as_str() {
        "zh" | "zh-cn" | "zh-hans" => "Simplified Chinese (简体中文)",
        "zh-tw" | "zh-hk" | "zh-hant" => "Traditional Chinese (繁體中文)",
        "en" | "en-us" | "en-gb" => "English",
        "ja" | "jp" => "Japanese (日本語)",
        "ko" | "kr" => "Korean (한국어)",
        "de" => "German",
        "fr" => "French",
        "es" => "Spanish",
        _ => "Simplified Chinese (简体中文)",
    }
}

fn strip_code_fences(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        let after_lang = rest
            .find('\n')
            .map(|idx| &rest[(idx + 1)..])
            .unwrap_or(rest);
        return after_lang.trim_end().trim_end_matches("```").trim();
    }
    trimmed
}

fn parse_openai_translation_payload(
    content: &str,
    inputs: &[(String, String)],
) -> Vec<TranslatedBlockItem> {
    let cleaned = strip_code_fences(content);
    let mut by_id: HashMap<String, String> = HashMap::new();

    // Try extracting a JSON object or JSON array even if the model added short preamble prose
    let json_slice = if let (Some(s), Some(e)) = (cleaned.find('{'), cleaned.rfind('}')) {
        if e > s {
            &cleaned[s..=e]
        } else {
            cleaned
        }
    } else if let (Some(s), Some(e)) = (cleaned.find('['), cleaned.rfind(']')) {
        if e > s {
            &cleaned[s..=e]
        } else {
            cleaned
        }
    } else {
        cleaned
    };

    if let Ok(val) = serde_json::from_str::<Value>(json_slice) {
        let arr = val
            .as_array()
            .or_else(|| val.get("items").and_then(Value::as_array))
            .or_else(|| val.get("translations").and_then(Value::as_array));
        if let Some(list) = arr {
            for (idx, item) in list.iter().enumerate() {
                if let Some(obj) = item.as_object() {
                    let id = obj
                        .get("id")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .or_else(|| inputs.get(idx).map(|(k, _)| k.clone()));
                    let tr = obj
                        .get("translation")
                        .or_else(|| obj.get("translatedText"))
                        .or_else(|| obj.get("text"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    if let (Some(id), Some(tr)) = (id, tr) {
                        by_id.insert(id, tr.to_string());
                    }
                } else if let Some((id, trimmed)) = item
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .and_then(|t| inputs.get(idx).map(|(id, _)| (id, t)))
                {
                    by_id.insert(id.clone(), trimmed.to_string());
                }
            }
        }
    }

    // Line-by-line fallback if a tiny local model ignored JSON formatting
    if by_id.is_empty() {
        let lines: Vec<&str> = cleaned
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if lines.len() == inputs.len() {
            for ((id, _), line) in inputs.iter().zip(lines.iter()) {
                by_id.insert(id.clone(), (*line).to_string());
            }
        } else if inputs.len() == 1 && !cleaned.is_empty() {
            by_id.insert(inputs[0].0.clone(), cleaned.to_string());
        }
    }

    inputs
        .iter()
        .map(|(id, src)| TranslatedBlockItem {
            id: id.clone(),
            source_text: src.clone(),
            translated_text: by_id.remove(id).unwrap_or_else(|| src.clone()),
        })
        .collect()
}

const MAX_TRANSLATE_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

async fn read_bounded_response_text(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<String, String> {
    if let Some(cl) = resp.content_length() {
        if cl > max_bytes as u64 {
            return Err("翻译接口响应体超过 8 MB 安全上限".to_string());
        }
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("读取翻译接口响应失败: {e}"))?
    {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err("翻译接口响应体超过 8 MB 安全上限".to_string());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn translation_http_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            let same_origin_policy = reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 5 {
                    return attempt.stop();
                }
                let next = attempt.url();
                if !matches!(next.scheme(), "http" | "https") {
                    return attempt.stop();
                }
                if let Some(prev) = attempt.previous().last() {
                    let same_origin = prev.scheme() == next.scheme()
                        && prev.host_str() == next.host_str()
                        && prev.port_or_known_default() == next.port_or_known_default();
                    if !same_origin {
                        return attempt.stop();
                    }
                }
                attempt.follow()
            });
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(35))
                .redirect(same_origin_policy)
                .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
                .build()
                .map_err(|e| format!("初始化翻译网络客户端失败: {e}"))
        })
        .as_ref()
        .map_err(|e| e.clone())
}

fn builtin_fast_http_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            let https_only_policy = reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 4 {
                    return attempt.stop();
                }
                let next = attempt.url();
                if next.scheme() != "https" || !next.username().is_empty() || next.password().is_some() {
                    return attempt.stop();
                }
                let Some(host) = next.host_str() else {
                    return attempt.stop();
                };
                let lower = host.to_ascii_lowercase();
                if lower.is_empty()
                    || lower == "localhost"
                    || lower.ends_with(".localhost")
                    || lower.ends_with(".local")
                    || lower.ends_with(".internal")
                    || lower.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok()
                {
                    return attempt.stop();
                }
                attempt.follow()
            });
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(10))
                .redirect(https_only_policy)
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/130.0.0.0 Safari/537.36")
                .build()
                .map_err(|e| format!("初始化内置翻译客户端失败: {e}"))
        })
        .as_ref()
        .map_err(|e| e.clone())
}

pub(crate) async fn call_translation_provider(
    cfg: &TranslationConfig,
    secret: &str,
    inputs: &[(String, String)],
    target_lang: &str,
) -> Result<(Vec<TranslatedBlockItem>, String), String> {
    if cfg.provider == TranslationProvider::None {
        return Err(
            "尚未配置屏幕翻译服务，请先在「设置 → 屏幕原位翻译」中选择本地 Ollama 或兼容接口"
                .to_string(),
        );
    }
    let endpoint = cfg.endpoint.trim();
    if !is_safe_translation_endpoint(endpoint) {
        return Err(
            "翻译服务地址必须使用 https://，或本地回环地址 http://127.0.0.1 / http://localhost"
                .to_string(),
        );
    }
    if cfg.provider == TranslationProvider::Deepl && !endpoint.starts_with("https://") {
        return Err("DeepL 翻译服务地址必须使用 https:// 加密连接".to_string());
    }

    let client = translation_http_client()?;

    match cfg.provider {
        TranslationProvider::None => unreachable!(),
        TranslationProvider::OpenaiCompatible => {
            if !is_loopback_http(endpoint) && secret.trim().is_empty() {
                return Err("远程兼容接口需要填写 API Key（本地 Ollama 无需密钥）".to_string());
            }
            let model = if cfg.model.trim().is_empty() {
                "qwen2.5:7b"
            } else {
                cfg.model.trim()
            };
            let url = build_openai_chat_url(endpoint);
            let target_label = target_lang_human_label(target_lang);
            let payload_items: Vec<Value> = inputs
                .iter()
                .map(|(id, text)| json!({ "id": id, "text": text }))
                .collect();
            let user_json = serde_json::to_string(&json!({ "items": payload_items }))
                .unwrap_or_else(|_| "{}".to_string());

            let script_rule = match parse_chinese_script_target(target_lang) {
                ChineseScriptTarget::Simplified => {
                    " Strictly output Mainland Simplified Chinese (简体中文) characters ONLY; never output Traditional Chinese characters."
                }
                ChineseScriptTarget::Traditional => {
                    " Strictly output Traditional Chinese (繁體中文) characters ONLY."
                }
                ChineseScriptTarget::Preserve => "",
            };
            let sys_prompt = format!(
                "You are a concise, accurate UI and subtitle translator. \
                 Translate each item's `text` into {target_label}.{script_rule} \
                 Keep technical identifiers, shortcuts, numbers, and code tokens intact. \
                 Keep translations compact so they fit cleanly over the original UI layout. \
                 Return ONLY valid JSON with the exact schema {{\"items\":[{{\"id\":\"...\",\"translation\":\"...\"}}]}} and no extra commentary."
            );

            let body = json!({
                "model": model,
                "temperature": 0.1,
                "messages": [
                    { "role": "system", "content": sys_prompt },
                    { "role": "user", "content": user_json }
                ]
            });

            let mut req = client.post(&url).json(&body);
            if !secret.trim().is_empty() {
                req = req.bearer_auth(secret.trim());
            }
            let resp = req
                .send()
                .await
                .map_err(|e| format!("连接翻译接口失败，请确认服务已启动且网络畅通 ({e})"))?;
            let status = resp.status();
            let text_body =
                read_bounded_response_text(resp, MAX_TRANSLATE_RESPONSE_BYTES).await?;
            if !status.is_success() {
                let snippet = scrub_secret_snippet(&text_body, secret);
                return Err(format!("翻译接口返回 HTTP {status}: {snippet}"));
            }
            let parsed: Value = serde_json::from_str(&text_body)
                .map_err(|e| format!("解析翻译接口响应失败: {e}"))?;
            let content = parsed
                .pointer("/choices/0/message/content")
                .and_then(Value::as_str)
                .ok_or_else(|| "翻译接口响应缺少 choices[0].message.content 字段".to_string())?;
            let items: Vec<TranslatedBlockItem> = parse_openai_translation_payload(content, inputs)
                .into_iter()
                .map(|mut item| {
                    item.translated_text =
                        normalize_chinese_script_for_target(&item.translated_text, target_lang);
                    item
                })
                .collect();
            let provider_label = if is_loopback_http(endpoint) {
                format!("本地接口 · {model}")
            } else {
                format!("OpenAI 兼容 · {model}")
            };
            Ok((items, provider_label))
        }
        TranslationProvider::Deepl => {
            if secret.trim().is_empty() {
                return Err("DeepL 翻译需要填写 API Auth Key".to_string());
            }
            let texts: Vec<&str> = inputs.iter().map(|(_, s)| s.as_str()).collect();
            let deepl_lang = map_deepl_target_lang(target_lang);
            let body = json!({
                "text": texts,
                "target_lang": deepl_lang
            });
            let resp = client
                .post(endpoint)
                .header(
                    reqwest::header::AUTHORIZATION,
                    format!("DeepL-Auth-Key {}", secret.trim()),
                )
                .json(&body)
                .send()
                .await
                .map_err(|e| format!("连接 DeepL 服务失败: {e}"))?;
            let status = resp.status();
            let text_body =
                read_bounded_response_text(resp, MAX_TRANSLATE_RESPONSE_BYTES).await?;
            if !status.is_success() {
                let snippet = scrub_secret_snippet(&text_body, secret);
                return Err(format!("DeepL 返回 HTTP {status}: {snippet}"));
            }
            let parsed: Value = serde_json::from_str(&text_body)
                .map_err(|e| format!("解析 DeepL 响应失败: {e}"))?;
            let list = parsed
                .get("translations")
                .and_then(Value::as_array)
                .ok_or_else(|| "DeepL 响应缺少 translations 字段".to_string())?;
            let items = inputs
                .iter()
                .enumerate()
                .map(|(idx, (id, src))| {
                    let tr = list
                        .get(idx)
                        .and_then(|v| v.get("text"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(src.as_str());
                    TranslatedBlockItem {
                        id: id.clone(),
                        source_text: src.clone(),
                        translated_text: normalize_chinese_script_for_target(tr, target_lang),
                    }
                })
                .collect();
            Ok((items, "DeepL".to_string()))
        }
    }
}

fn is_already_target_language(text: &str, target_lang: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return true;
    }
    let tl = target_lang.trim().to_ascii_lowercase();
    if tl.starts_with("zh") {
        let mut cjk = 0usize;
        let mut latin = 0usize;
        for ch in trimmed.chars() {
            if ('\u{4E00}'..='\u{9FFF}').contains(&ch) {
                cjk += 1;
            } else if ch.is_ascii_alphabetic() {
                latin += 1;
            }
        }
        return cjk >= 2 && cjk >= latin;
    }
    false
}

fn map_gtx_target_lang(lang: &str) -> &'static str {
    match lang.trim().to_ascii_lowercase().as_str() {
        "zh" | "zh-cn" | "zh-hans" => "zh-CN",
        "zh-tw" | "zh-hk" | "zh-hant" => "zh-TW",
        "en" | "en-us" | "en-gb" => "en",
        "ja" | "jp" => "ja",
        "ko" | "kr" => "ko",
        "de" => "de",
        "fr" => "fr",
        "es" => "es",
        _ => "zh-CN",
    }
}

pub(crate) fn parse_google_gtx_response(raw_json: &str) -> Option<String> {
    let val: Value = serde_json::from_str(raw_json).ok()?;
    let outer = val.as_array()?.first()?.as_array()?;
    let mut joined = String::new();
    for seg in outer {
        if let Some(piece) = seg.as_array().and_then(|a| a.first()).and_then(Value::as_str) {
            joined.push_str(piece);
        }
    }
    let out = joined.trim();
    if out.is_empty() {
        None
    } else {
        Some(out.to_string())
    }
}

enum GtxBatchOutcome {
    Translated(Vec<String>),
    LineMismatch,
    NetworkFailed,
}

async fn translate_batch_via_gtx(
    client: &reqwest::Client,
    lines: &[String],
    tl: &str,
) -> GtxBatchOutcome {
    if lines.is_empty() {
        return GtxBatchOutcome::Translated(Vec::new());
    }
    let sanitized: Vec<String> = lines
        .iter()
        .map(|s| s.replace(['\r', '\n'], " ").trim().to_string())
        .collect();
    let payload = sanitized.join("\n");
    let Ok(resp) = client
        .get("https://translate.googleapis.com/translate_a/single")
        .query(&[
            ("client", "gtx"),
            ("sl", "auto"),
            ("tl", tl),
            ("dt", "t"),
            ("q", payload.as_str()),
        ])
        .send()
        .await
    else {
        return GtxBatchOutcome::NetworkFailed;
    };
    if !resp.status().is_success() {
        return GtxBatchOutcome::NetworkFailed;
    }
    let Ok(body) = read_bounded_response_text(resp, 512 * 1024).await else {
        return GtxBatchOutcome::NetworkFailed;
    };
    let Some(translated) = parse_google_gtx_response(&body) else {
        return GtxBatchOutcome::LineMismatch;
    };
    let split: Vec<String> = translated
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if split.len() == lines.len() {
        GtxBatchOutcome::Translated(split)
    } else if lines.len() == 1 {
        GtxBatchOutcome::Translated(vec![translated.trim().to_string()])
    } else {
        GtxBatchOutcome::LineMismatch
    }
}

async fn translate_single_via_mymemory(
    client: &reqwest::Client,
    text: &str,
    tl: &str,
) -> Option<String> {
    let langpair = format!("en|{tl}");
    let resp = client
        .get("https://api.mymemory.translated.net/get")
        .query(&[("q", text), ("langpair", langpair.as_str())])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = read_bounded_response_text(resp, 256 * 1024).await.ok()?;
    let val: Value = serde_json::from_str(&body).ok()?;
    val.pointer("/responseData/translatedText")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Zero-config fast subtitle/lyrics translator used automatically whenever the user has not
/// configured a custom LLM/DeepL endpoint (or as a graceful fallback if a remote endpoint fails).
pub(crate) async fn call_builtin_fast_translator(
    inputs: &[(String, String)],
    target_lang: &str,
) -> Result<(Vec<TranslatedBlockItem>, String), String> {
    if inputs.is_empty() {
        return Ok((Vec::new(), "内置实时翻译".to_string()));
    }
    let client = builtin_fast_http_client()?;

    let tl = map_gtx_target_lang(target_lang);
    let mut results: Vec<TranslatedBlockItem> = inputs
        .iter()
        .map(|(id, src)| TranslatedBlockItem {
            id: id.clone(),
            source_text: src.clone(),
            translated_text: String::new(),
        })
        .collect();

    let need_indices: Vec<usize> = inputs
        .iter()
        .enumerate()
        .filter(|(_, (_, src))| !is_already_target_language(src, tl))
        .map(|(idx, _)| idx)
        .collect();

    let mut translated_any = false;
    let mut gtx_unreachable = false;
    let mut mymemory_failures = 0usize;
    for batch in need_indices.chunks(16) {
        let batch_texts: Vec<String> = batch.iter().map(|&i| inputs[i].1.clone()).collect();
        if !gtx_unreachable {
            match translate_batch_via_gtx(client, &batch_texts, tl).await {
                GtxBatchOutcome::Translated(trs) => {
                    for (&orig_idx, tr) in batch.iter().zip(trs) {
                        let normalized = normalize_chinese_script_for_target(tr.trim(), tl);
                        if !normalized.is_empty()
                            && !normalized.eq_ignore_ascii_case(inputs[orig_idx].1.trim())
                        {
                            results[orig_idx].translated_text = normalized;
                            translated_any = true;
                        }
                    }
                    continue;
                }
                GtxBatchOutcome::NetworkFailed => {
                    // Avoid cascading 4-line retries against an unreachable host
                    gtx_unreachable = true;
                }
                GtxBatchOutcome::LineMismatch => {
                    // Only split into smaller 4-line batches on newline-alignment mismatch
                    for mini in batch.chunks(4) {
                        let mini_texts: Vec<String> =
                            mini.iter().map(|&i| inputs[i].1.clone()).collect();
                        if let GtxBatchOutcome::Translated(trs) =
                            translate_batch_via_gtx(client, &mini_texts, tl).await
                        {
                            for (&orig_idx, tr) in mini.iter().zip(trs) {
                                let normalized =
                                    normalize_chinese_script_for_target(tr.trim(), tl);
                                if !normalized.is_empty() {
                                    results[orig_idx].translated_text = normalized;
                                    translated_any = true;
                                }
                            }
                        } else {
                            for &orig_idx in mini {
                                if mymemory_failures >= 3 {
                                    break;
                                }
                                if let Some(tr) =
                                    translate_single_via_mymemory(client, &inputs[orig_idx].1, tl)
                                        .await
                                {
                                    let normalized =
                                        normalize_chinese_script_for_target(tr.trim(), tl);
                                    if !normalized.is_empty() {
                                        results[orig_idx].translated_text = normalized;
                                        translated_any = true;
                                    }
                                } else {
                                    mymemory_failures += 1;
                                }
                            }
                        }
                    }
                    continue;
                }
            }
        }

        // Fallback to MyMemory with fast circuit-breaker (max 3 consecutive failures)
        for &orig_idx in batch {
            if mymemory_failures >= 3 {
                break;
            }
            if let Some(tr) =
                translate_single_via_mymemory(client, &inputs[orig_idx].1, tl).await
            {
                let normalized = normalize_chinese_script_for_target(tr.trim(), tl);
                if !normalized.is_empty() {
                    results[orig_idx].translated_text = normalized;
                    translated_any = true;
                    mymemory_failures = 0;
                }
            } else {
                mymemory_failures += 1;
            }
        }
        if mymemory_failures >= 3 {
            break;
        }
    }

    if !need_indices.is_empty() && !translated_any {
        return Err("实时翻译连接超时，请检查网络或在设置中配置本地离线翻译".to_string());
    }
    Ok((results, "内置快速双语翻译".to_string()))
}

/// Translates subtitle/lyric cues using the user's configured LLM/Ollama/DeepL provider when set.
/// If the user explicitly configured a local loopback provider (strictly offline privacy intent),
/// errors are propagated instead of silently leaking text to third-party cloud translators.
pub(crate) async fn translate_cues_with_zero_config_fallback(
    cfg: &TranslationConfig,
    secret: &str,
    inputs: &[(String, String)],
    target_lang: &str,
) -> Result<(Vec<TranslatedBlockItem>, String), String> {
    if cfg.provider != TranslationProvider::None {
        match call_translation_provider(cfg, secret, inputs, target_lang).await {
            Ok(res) => return Ok(res),
            Err(err) => {
                if is_loopback_http(&cfg.endpoint) {
                    return Err(format!("本地离线翻译服务调用失败（已拦截外发以保护隐私）：{err}"));
                }
            }
        }
    }
    call_builtin_fast_translator(inputs, target_lang).await
}

#[tauri::command]
pub async fn save_translation_config(
    app: AppHandle,
    mut config: TranslationConfig,
    secret: Option<String>,
    clear_secret: Option<bool>,
) -> Result<TranslationConfig, String> {
    config.endpoint = config.endpoint.trim().to_string();
    config.model = config.model.trim().to_string();
    if config.target_lang.trim().is_empty() {
        config.target_lang = "zh-CN".to_string();
    } else {
        config.target_lang = config.target_lang.trim().to_string();
    }

    if (config.enabled || config.provider != TranslationProvider::None)
        && !config.endpoint.is_empty()
        && !is_safe_translation_endpoint(&config.endpoint)
    {
        return Err(
            "翻译服务地址必须以 https:// 开头，或使用本地地址 http://127.0.0.1 / http://localhost"
                .to_string(),
        );
    }

    let app_bg = app.clone();
    let (saved_cfg, updated_settings) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        if clear_secret.unwrap_or(false) {
            st.clear_translation_secret();
        } else if let Some(raw_secret) = secret.filter(|s| !s.trim().is_empty()) {
            st.save_translation_secret(&raw_secret)?;
        }
        config.has_secret = st.has_translation_secret();
        let mut guard = st
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?;
        guard.translation_config = config.clone();
        st.persist_settings(&guard);
        Ok::<(TranslationConfig, pinshot_core::AppSettings), String>((config, guard.clone()))
    })
    .await
    .map_err(|e| format!("保存翻译配置线程异常: {e}"))??;

    let _ = app.emit("settings-updated", &updated_settings);
    Ok(saved_cfg)
}

#[tauri::command]
pub async fn test_translation_config(
    app: AppHandle,
    config: TranslationConfig,
    secret_override: Option<String>,
) -> Result<String, String> {
    let app_bg = app.clone();
    let (saved_endpoint, stored_secret) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let saved_ep = st
            .settings
            .lock()
            .map(|s| s.translation_config.endpoint.clone())
            .unwrap_or_default();
        let sec = st.load_translation_secret().unwrap_or_default();
        (saved_ep, sec)
    })
    .await
    .map_err(|e| format!("读取翻译密钥线程异常: {e}"))?;

    // Only reuse the stored keyring secret when the test endpoint matches the persisted origin
    // so changing the URL (or an untrusted call) can never exfiltrate saved API keys.
    let same_origin_secret = if urls_share_origin_strict(&config.endpoint, &saved_endpoint) {
        stored_secret.as_str()
    } else {
        ""
    };
    let effective_secret = secret_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(same_origin_secret)
        .to_string();

    let started = Instant::now();
    let sample = vec![(
        "probe_1".to_string(),
        "Capture screen and translate in place.".to_string(),
    )];
    let target = if config.target_lang.trim().is_empty() {
        "zh-CN"
    } else {
        config.target_lang.trim()
    };
    let (items, label) =
        call_translation_provider(&config, &effective_secret, &sample, target).await?;
    let elapsed = started.elapsed().as_millis();
    let translated = items
        .first()
        .map(|it| it.translated_text.as_str())
        .unwrap_or("");
    Ok(format!("连接成功（{label} · {elapsed} ms）：{translated}"))
}

#[tauri::command]
pub async fn translate_ocr_blocks(
    app: AppHandle,
    state: State<'_, AppState>,
    blocks: Vec<OcrTextBlock>,
    target_lang: Option<String>,
) -> Result<ScreenTranslationResult, String> {
    let app_chk = app.clone();
    let unlocked = tauri::async_runtime::spawn_blocking(move || {
        app_chk
            .state::<AppState>()
            .is_pro_feature_unlocked(ProFeatureKey::OfflineOcr)
    })
    .await
    .map_err(|e| format!("校验授权状态失败: {e}"))?;
    if !unlocked {
        let app_pw = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            app_pw
                .state::<AppState>()
                .track_paywall_view(Some(ProFeatureKey::OfflineOcr));
        })
        .await;
        if let Ok(mut trig) = state.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::OfflineOcr);
        }
        let _ = windows::open_paywall_window(&app);
        return Err("屏幕原位覆盖翻译为 Pro 专业版功能".to_string());
    }

    let app_ctx = app.clone();
    let (cfg, secret) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_ctx.state::<AppState>();
        let cfg = st
            .settings
            .lock()
            .map(|s| s.translation_config.clone())
            .unwrap_or_default();
        let secret = st.load_translation_secret().unwrap_or_default();
        (cfg, secret)
    })
    .await
    .map_err(|e| format!("读取翻译配置异常: {e}"))?;

    let mut total_bytes = 0usize;
    let mut inputs: Vec<(String, String)> = Vec::new();
    for b in blocks.into_iter().take(MAX_TRANSLATE_BLOCKS) {
        let trimmed: String = b.text.trim().chars().take(MAX_TRANSLATE_BLOCK_CHARS).collect();
        if trimmed.is_empty() {
            continue;
        }
        if total_bytes.saturating_add(trimmed.len()) > MAX_TRANSLATE_TOTAL_BYTES {
            break;
        }
        total_bytes = total_bytes.saturating_add(trimmed.len());
        inputs.push((b.id, trimmed));
    }

    if inputs.is_empty() {
        return Err("当前画面没有可翻译的识别文本块".to_string());
    }

    let effective_lang = target_lang
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if cfg.target_lang.trim().is_empty() {
                "zh-CN"
            } else {
                cfg.target_lang.trim()
            }
        })
        .to_string();

    let started = Instant::now();
    let (items, provider_label) =
        call_translation_provider(&cfg, &secret, &inputs, &effective_lang).await?;

    Ok(ScreenTranslationResult {
        target_lang: effective_lang,
        provider_label,
        items,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

#[tauri::command]
pub async fn store_rendered_png_frame(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<String, String> {
    let png_bytes = extract_raw_ipc_bytes(request)?;
    let frame = tauri::async_runtime::spawn_blocking(move || {
        decode_image_bytes(&png_bytes).map_err(|e| format!("解码渲染图像失败: {e}"))
    })
    .await
    .map_err(|e| format!("解码渲染图像线程异常: {e}"))??;

    let (frame_id, entry) = {
        let mut store = state
            .frames
            .lock()
            .map_err(|_| "frames lock poisoned".to_string())?;
        store.insert_and_get_entry(frame, "tr_pin")
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
    Ok(frame_id)
}

#[tauri::command]
pub async fn copy_rendered_png(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let png_bytes = extract_raw_ipc_bytes(request)?;
    tauri::async_runtime::spawn_blocking(move || {
        let frame = decode_image_bytes(&png_bytes).map_err(|e| format!("解码译文图像失败: {e}"))?;
        copy_rgba_to_clipboard(&frame).map_err(|e| format!("复制译文图片失败: {e}"))
    })
    .await
    .map_err(|e| format!("复制译文图片线程异常: {e}"))?
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct SaveRenderedPngMeta {
    target_path: Option<String>,
    tag: Option<String>,
}

/// Saves a rendered PNG image (such as a Split-Compare composite or in-place translated overlay)
/// sent via zero-JSON binary framing `[u32_le meta_len][json_meta][png_bytes]` using the user's
/// save policy (`explicit_target_path` or `Download/PinShot/<filename_template>`).
#[tauri::command]
pub async fn save_rendered_png(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<String, String> {
    let raw = extract_raw_ipc_bytes(request)?;
    let (meta_bytes, png_slice) = parse_framed_binary_payload(&raw)?;
    let meta: SaveRenderedPngMeta =
        serde_json::from_slice(meta_bytes).map_err(|e| format!("解析保存参数失败: {e}"))?;
    let png_bytes = png_slice.to_vec();
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let tag = meta
        .tag
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Compare")
        .to_string();

    let default_dir = state.effective_images_dir();
    tauri::async_runtime::spawn_blocking(move || {
        let frame = decode_image_bytes(&png_bytes).map_err(|e| format!("解码导出图像失败: {e}"))?;
        save_frame_with_policy(
            &frame,
            &tag,
            &settings,
            meta.target_path.as_deref(),
            &default_dir,
        )
    })
    .await
    .map_err(|e| format!("保存导出图像线程异常: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translation_endpoint_policy_allows_https_and_loopback_only() {
        assert!(is_safe_translation_endpoint("https://api.openai.com/v1"));
        assert!(is_safe_translation_endpoint(
            "https://api-free.deepl.com/v2/translate"
        ));
        assert!(is_safe_translation_endpoint("http://127.0.0.1:11434/v1"));
        assert!(is_safe_translation_endpoint("http://localhost:1234/v1"));
        assert!(is_safe_translation_endpoint("http://[::1]:11434/v1"));
        assert!(!is_safe_translation_endpoint("http://example.com/v1"));
        assert!(!is_safe_translation_endpoint("https://169.254.169.254/latest"));
        assert!(!is_safe_translation_endpoint("https://[::ffff:169.254.169.254]/v1"));
        assert!(!is_safe_translation_endpoint("https://sub.localhost/v1"));
        assert!(!is_safe_translation_endpoint("file:///etc/passwd"));
        assert!(!is_safe_translation_endpoint(""));
        assert_eq!(
            scrub_secret_snippet("err Bearer sk-secret-12345 failed", "sk-secret-12345"),
            "err Bearer [REDACTED] failed"
        );
        assert!(urls_share_origin_strict(
            "https://api.openai.com/v1",
            "https://api.openai.com/v1/chat/completions"
        ));
        assert!(!urls_share_origin_strict(
            "https://api.openai.com/v1",
            "https://evil.example/v1"
        ));
    }

    #[test]
    fn openai_translation_parser_handles_fenced_json_and_fallback_lines() {
        let inputs = vec![
            ("b1".to_string(), "Save File".to_string()),
            ("b2".to_string(), "Cancel".to_string()),
        ];
        let fenced = "```json\n{\"items\":[{\"id\":\"b1\",\"translation\":\"保存文件\"},{\"id\":\"b2\",\"translation\":\"取消\"}]}\n```";
        let out = parse_openai_translation_payload(fenced, &inputs);
        assert_eq!(out[0].translated_text, "保存文件");
        assert_eq!(out[1].translated_text, "取消");

        let plain = "保存文件\n取消";
        let out2 = parse_openai_translation_payload(plain, &inputs);
        assert_eq!(out2[0].translated_text, "保存文件");
        assert_eq!(out2[1].translated_text, "取消");

        assert_eq!(
            build_openai_chat_url("http://127.0.0.1:11434/v1/"),
            "http://127.0.0.1:11434/v1/chat/completions"
        );
        assert_eq!(map_deepl_target_lang("zh-CN"), "ZH-HANS");
        assert_eq!(map_deepl_target_lang("ja"), "JA");
        assert!(is_already_target_language("这是一句中文歌词", "zh-CN"));
        assert!(!is_already_target_language("Catch my breath", "zh-CN"));
        let gtx = r#"[[["屏住呼吸\n","Catch my breath\n",null,null,3],["我不想落后","I don't wanna fall behind",null,null,3]],null,"en"]"#;
        assert_eq!(
            parse_google_gtx_response(gtx).as_deref(),
            Some("屏住呼吸\n我不想落后")
        );
    }
}
