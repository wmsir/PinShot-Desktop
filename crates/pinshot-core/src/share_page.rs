//! Branded static HTML share-page generator with optional client-side password gate,
//! expiration countdown / lock screen, zoomable image/video viewer, download button,
//! and optional comment webhook submission. Zero external assets or dependencies.

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// Upload metadata for PinShot's zero-config official hosted cloud share service (`fwpt.cn`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OfficialCloudShareUploadOptions {
    pub title: String,
    pub mime_type: String,
    pub password: String,
    pub expires_hours: u32,
    pub allow_download: bool,
    pub folder_slug: String,
    pub width: u32,
    pub height: u32,
    pub copy_to_clipboard: bool,
}

/// Response returned after publishing a 1-click official hosted cloud share link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OfficialCloudShareResult {
    pub short_id: String,
    pub share_url: String,
    pub raw_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_slug: Option<String>,
    pub manage_token: String,
    pub expires_at: u64,
    pub size_bytes: u64,
    pub mime_type: String,
    pub copied_to_clipboard: bool,
}

/// Numbered spatial pin comment (`#1`, `#2`...) anchored to `(x_pct, y_pct)` on a shared frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OfficialCloudShareComment {
    pub id: String,
    pub pin_number: u32,
    pub author: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_pct: Option<f64>,
    pub created_at: u64,
}

/// Live view analytics and spatial pin comments snapshot for an official cloud share.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OfficialCloudShareStats {
    pub short_id: String,
    pub title: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub width: u32,
    pub height: u32,
    pub created_at: u64,
    pub expires_at: u64,
    pub allow_download: bool,
    pub password_protected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_slug: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_url: Option<String>,
    pub share_url: String,
    pub view_count: u64,
    pub last_viewed_at: u64,
    pub comment_count: u32,
    pub comments: Vec<OfficialCloudShareComment>,
}

/// Validates an official cloud share short ID (`[a-zA-Z0-9_-]{8,16}`).
pub fn sanitize_share_short_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if (8..=16).contains(&trimmed.len())
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        Ok(trimmed.to_string())
    } else {
        Err("分享短链标识格式无效".to_string())
    }
}

/// Validates an optional team shared folder slug (`[a-zA-Z0-9_-]{2,48}`).
pub fn sanitize_share_folder_slug(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if (2..=48).contains(&trimmed.len())
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        Ok(Some(trimmed.to_string()))
    } else {
        Err("团队共享空间标识仅支持 2–48 位英文字母、数字、连字符或下划线".to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharePageOptions {
    pub title: String,
    pub brand_name: String,
    pub media_url: String,
    pub media_kind: String,
    pub width: u32,
    pub height: u32,
    pub password_hint: String,
    pub encrypted_payload_b64: String,
    pub salt_b64: String,
    pub iv_b64: String,
    pub expires_at_epoch_ms: u64,
    pub allow_download: bool,
    pub comment_webhook_url: String,
}

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Serializes a string as a safe JSON literal that cannot break out of `<script>` tags.
fn escape_json_for_script(value: &serde_json::Value) -> String {
    let raw = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string());
    raw.replace('&', "\\u0026")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

fn sanitize_media_url(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let is_http = lower.starts_with("https://") || lower.starts_with("http://");
    let is_safe_data = (lower.starts_with("data:image/") && !lower.starts_with("data:image/svg"))
        || lower.starts_with("data:video/");
    let is_safe_rel =
        (trimmed.starts_with("./") || trimmed.starts_with('/')) && !trimmed.contains("..");
    if is_http || is_safe_data || is_safe_rel {
        Some(trimmed)
    } else {
        None
    }
}

fn sanitize_webhook_url(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        Some(trimmed)
    } else {
        None
    }
}

fn normalize_media_kind(raw: &str) -> &'static str {
    if raw.trim().eq_ignore_ascii_case("video") {
        "video"
    } else {
        "image"
    }
}

/// Renders a sleek, self-contained, XSS-safe branded HTML5 share page that works on any
/// static object storage, WebDAV server, or NAS without backend runtime requirements.
pub fn render_branded_share_html(opts: &SharePageOptions) -> String {
    let title_clean = if opts.title.trim().is_empty() {
        "瞬贴分享"
    } else {
        opts.title.trim()
    };
    let brand_clean = if opts.brand_name.trim().is_empty() {
        "瞬贴 PinShot"
    } else {
        opts.brand_name.trim()
    };
    let hint_clean = opts.password_hint.trim();
    let media_kind = normalize_media_kind(&opts.media_kind);
    let is_encrypted = !opts.encrypted_payload_b64.trim().is_empty();
    let safe_media_url = if is_encrypted {
        ""
    } else {
        sanitize_media_url(&opts.media_url).unwrap_or("")
    };
    let safe_webhook = sanitize_webhook_url(&opts.comment_webhook_url).unwrap_or("");

    let esc_title = escape_html(title_clean);
    let esc_brand = escape_html(brand_clean);
    let esc_hint = escape_html(hint_clean);
    let esc_media_url = escape_html(safe_media_url);

    let config_json = serde_json::json!({
        "title": title_clean,
        "brandName": brand_clean,
        "mediaUrl": safe_media_url,
        "mediaKind": media_kind,
        "width": opts.width,
        "height": opts.height,
        "encrypted": is_encrypted,
        "encryptedPayloadB64": opts.encrypted_payload_b64.trim(),
        "saltB64": opts.salt_b64.trim(),
        "ivB64": opts.iv_b64.trim(),
        "expiresAtEpochMs": opts.expires_at_epoch_ms,
        "allowDownload": opts.allow_download,
        "commentWebhookUrl": safe_webhook,
    });
    let safe_config_literal = escape_json_for_script(&config_json);

    let mut html = String::with_capacity(12_288);
    let _ = writeln!(&mut html, "<!DOCTYPE html>");
    let _ = writeln!(&mut html, "<html lang=\"zh-CN\">");
    let _ = writeln!(&mut html, "<head>");
    let _ = writeln!(&mut html, "  <meta charset=\"UTF-8\" />");
    let _ = writeln!(
        &mut html,
        "  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" />"
    );
    let _ = writeln!(&mut html, "  <title>{esc_title} · {esc_brand}</title>");
    let _ = writeln!(&mut html, "  <style>");
    let _ = writeln!(
        &mut html,
        "    :root {{ --bg:#0b0e16; --panel:#161923; --panel-soft:#1e2230; --ink:#eef2ff; --muted:#9aa3bc; --line:rgba(195,198,216,.18); --brand:#2563eb; --brand-hover:#3b82f6; --ok:#10b981; --warn:#f59e0b; --danger:#ef4444; }}"
    );
    let _ = writeln!(
        &mut html,
        "    @media (prefers-color-scheme: light) {{ :root {{ --bg:#f4f6fb; --panel:#ffffff; --panel-soft:#f1f5f9; --ink:#0f172a; --muted:#475569; --line:#e2e8f0; --brand:#004ccd; --brand-hover:#0f62fe; --ok:#059669; --warn:#b45309; --danger:#dc2626; }} }}"
    );
    let _ = writeln!(&mut html, "    * {{ box-sizing:border-box; }}");
    let _ = writeln!(
        &mut html,
        "    body {{ margin:0; min-height:100vh; background:var(--bg); color:var(--ink); font-family:-apple-system,BlinkMacSystemFont,'Segoe UI','PingFang SC','Microsoft YaHei',sans-serif; display:flex; flex-direction:column; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .topbar {{ position:sticky; top:0; z-index:20; display:flex; align-items:center; justify-content:space-between; gap:12px; flex-wrap:wrap; padding:12px 20px; background:var(--panel); border-bottom:1px solid var(--line); }}"
    );
    let _ = writeln!(
        &mut html,
        "    .brand-block {{ display:flex; align-items:center; gap:10px; min-width:0; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .brand-badge {{ display:inline-flex; align-items:center; padding:3px 10px; border-radius:999px; background:rgba(37,99,235,.15); color:var(--brand-hover); font-size:12px; font-weight:700; white-space:nowrap; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .page-title {{ margin:0; font-size:16px; font-weight:700; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; max-width:52vw; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .meta-row {{ display:flex; align-items:center; gap:8px; flex-wrap:wrap; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .pill {{ display:inline-flex; align-items:center; gap:5px; padding:4px 10px; border-radius:999px; font-size:12px; color:var(--muted); background:var(--panel-soft); border:1px solid var(--line); font-variant-numeric:tabular-nums; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .pill.warn {{ color:var(--warn); }}"
    );
    let _ = writeln!(
        &mut html,
        "    .btn {{ display:inline-flex; align-items:center; justify-content:center; gap:6px; height:32px; padding:0 12px; border-radius:8px; border:1px solid var(--line); background:var(--panel-soft); color:var(--ink); font-size:12.5px; font-weight:600; cursor:pointer; text-decoration:none; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .btn:hover {{ border-color:var(--brand-hover); }}"
    );
    let _ = writeln!(
        &mut html,
        "    .btn.primary {{ background:var(--brand); border-color:var(--brand); color:#fff; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .btn.primary:hover {{ background:var(--brand-hover); }}"
    );
    let _ = writeln!(
        &mut html,
        "    .main {{ flex:1; width:100%; max-width:1180px; margin:0 auto; padding:20px 16px 40px; display:flex; flex-direction:column; gap:16px; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .gate-card {{ max-width:440px; width:100%; margin:48px auto; padding:28px 26px; border-radius:16px; background:var(--panel); border:1px solid var(--line); box-shadow:0 16px 40px rgba(0,0,0,.22); text-align:center; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .gate-icon {{ font-size:32px; margin-bottom:10px; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .gate-card h2 {{ margin:0 0 8px; font-size:18px; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .gate-desc {{ margin:0 0 18px; color:var(--muted); font-size:13.5px; line-height:1.5; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .field {{ width:100%; height:40px; padding:0 12px; border-radius:10px; border:1px solid var(--line); background:var(--panel-soft); color:var(--ink); font-size:14px; outline:none; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .field:focus {{ border-color:var(--brand-hover); }}"
    );
    let _ = writeln!(
        &mut html,
        "    .gate-actions {{ margin-top:12px; display:flex; gap:8px; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .gate-actions .btn {{ flex:1; height:38px; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .gate-err {{ margin:10px 0 0; min-height:18px; font-size:12.5px; color:var(--danger); }}"
    );
    let _ = writeln!(
        &mut html,
        "    .viewer-shell {{ background:var(--panel); border:1px solid var(--line); border-radius:16px; overflow:hidden; box-shadow:0 10px 30px rgba(0,0,0,.16); }}"
    );
    let _ = writeln!(
        &mut html,
        "    .viewer-tools {{ display:flex; align-items:center; justify-content:space-between; gap:8px; flex-wrap:wrap; padding:10px 14px; border-bottom:1px solid var(--line); background:var(--panel-soft); }}"
    );
    let _ = writeln!(
        &mut html,
        "    .zoom-group {{ display:inline-flex; align-items:center; gap:6px; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .stage {{ position:relative; min-height:320px; max-height:76vh; overflow:auto; display:flex; align-items:center; justify-content:center; padding:18px; background:radial-gradient(circle at top, rgba(37,99,235,.08), transparent 60%); }}"
    );
    let _ = writeln!(
        &mut html,
        "    .stage img {{ display:block; max-width:100%; height:auto; border-radius:10px; box-shadow:0 10px 32px rgba(0,0,0,.25); transition:transform 140ms ease; cursor:zoom-in; transform-origin:center center; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .stage img.zoomed {{ cursor:zoom-out; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .stage video {{ display:block; max-width:100%; max-height:70vh; border-radius:10px; background:#000; box-shadow:0 10px 32px rgba(0,0,0,.28); }}"
    );
    let _ = writeln!(
        &mut html,
        "    .share-note {{ padding:12px 16px; border-top:1px solid var(--line); font-size:13.5px; color:var(--muted); }}"
    );
    let _ = writeln!(
        &mut html,
        "    .comment-card {{ background:var(--panel); border:1px solid var(--line); border-radius:14px; padding:16px 18px; display:flex; flex-direction:column; gap:10px; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .comment-card h3 {{ margin:0; font-size:14px; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .comment-row {{ display:grid; grid-template-columns:180px 1fr auto; gap:8px; }}"
    );
    let _ = writeln!(
        &mut html,
        "    @media (max-width:640px) {{ .comment-row {{ grid-template-columns:1fr; }} }}"
    );
    let _ = writeln!(
        &mut html,
        "    .comment-status {{ font-size:12px; color:var(--muted); min-height:16px; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .hidden {{ display:none !important; }}"
    );
    let _ = writeln!(
        &mut html,
        "    footer {{ text-align:center; padding:14px 16px 24px; color:var(--muted); font-size:12px; }}"
    );
    let _ = writeln!(&mut html, "  </style>");
    let _ = writeln!(&mut html, "</head>");
    let _ = writeln!(&mut html, "<body>");

    // Header
    let _ = writeln!(&mut html, "  <header class=\"topbar\">");
    let _ = writeln!(&mut html, "    <div class=\"brand-block\">");
    let _ = writeln!(&mut html, "      <span class=\"brand-badge\">{esc_brand}</span>");
    let _ = writeln!(&mut html, "      <h1 class=\"page-title\">{esc_title}</h1>");
    let _ = writeln!(&mut html, "    </div>");
    let _ = writeln!(&mut html, "    <div class=\"meta-row\">");
    if opts.width > 0 && opts.height > 0 {
        let _ = writeln!(
            &mut html,
            "      <span class=\"pill\">{} × {}</span>",
            opts.width, opts.height
        );
    }
    if opts.expires_at_epoch_ms > 0 {
        let _ = writeln!(
            &mut html,
            "      <span id=\"expiry-pill\" class=\"pill warn\" data-expires-ms=\"{}\">有效期校验中…</span>",
            opts.expires_at_epoch_ms
        );
    }
    if opts.allow_download {
        let dl_href = if is_encrypted || esc_media_url.is_empty() {
            "#"
        } else {
            &esc_media_url
        };
        let dl_hidden = if is_encrypted { " hidden" } else { "" };
        let _ = writeln!(
            &mut html,
            "      <a id=\"download-btn\" class=\"btn primary{dl_hidden}\" href=\"{dl_href}\" download aria-label=\"下载原文件\">下载原文件</a>"
        );
    }
    let _ = writeln!(&mut html, "    </div>");
    let _ = writeln!(&mut html, "  </header>");

    let _ = writeln!(&mut html, "  <main class=\"main\">");

    // Expired lock screen (toggled client-side when expires_at_epoch_ms has elapsed)
    let _ = writeln!(
        &mut html,
        "    <section id=\"expired-gate\" class=\"gate-card hidden\" role=\"status\" aria-live=\"polite\">"
    );
    let _ = writeln!(&mut html, "      <div class=\"gate-icon\">⏱️</div>");
    let _ = writeln!(&mut html, "      <h2>此分享链接已过期</h2>");
    let _ = writeln!(
        &mut html,
        "      <p class=\"gate-desc\">内容已超过设定的访问有效期，如需继续查看请联系分享者重新发送。</p>"
    );
    let _ = writeln!(&mut html, "    </section>");

    // Password unlock screen (visible initially when encrypted)
    let gate_hidden = if is_encrypted { "" } else { " hidden" };
    let _ = writeln!(
        &mut html,
        "    <section id=\"password-gate\" class=\"gate-card{gate_hidden}\" aria-label=\"访问密码验证\">"
    );
    let _ = writeln!(&mut html, "      <div class=\"gate-icon\">🔒</div>");
    let _ = writeln!(&mut html, "      <h2>访问密码保护</h2>");
    let _ = writeln!(
        &mut html,
        "      <p class=\"gate-desc\">该分享内容已启用访问密码保护，请输入密码解锁查看。</p>"
    );
    if !esc_hint.is_empty() {
        let _ = writeln!(
            &mut html,
            "      <p class=\"gate-desc\">密码提示：{esc_hint}</p>"
        );
    }
    let _ = writeln!(&mut html, "      <form id=\"unlock-form\">");
    let _ = writeln!(
        &mut html,
        "        <input id=\"unlock-input\" class=\"field\" type=\"password\" autocomplete=\"off\" placeholder=\"请输入访问密码\" aria-label=\"输入访问密码\" required />"
    );
    let _ = writeln!(&mut html, "        <div class=\"gate-actions\">");
    let _ = writeln!(
        &mut html,
        "          <button id=\"unlock-btn\" class=\"btn primary\" type=\"submit\" aria-label=\"验证密码并解锁查看\">解锁查看</button>"
    );
    let _ = writeln!(&mut html, "        </div>");
    let _ = writeln!(
        &mut html,
        "        <p id=\"unlock-err\" class=\"gate-err\" role=\"alert\"></p>"
    );
    let _ = writeln!(&mut html, "      </form>");
    let _ = writeln!(&mut html, "    </section>");

    // Viewer card (hidden initially when encrypted)
    let viewer_hidden = if is_encrypted { " hidden" } else { "" };
    let _ = writeln!(
        &mut html,
        "    <section id=\"viewer-card\" class=\"viewer-shell{viewer_hidden}\" aria-label=\"媒体预览区\">"
    );
    let _ = writeln!(&mut html, "      <div class=\"viewer-tools\">");
    let _ = writeln!(&mut html, "        <span class=\"pill\">{}</span>", if media_kind == "video" { "视频预览" } else { "高清图片预览" });
    if media_kind != "video" {
        let _ = writeln!(&mut html, "        <div class=\"zoom-group\">");
        let _ = writeln!(
            &mut html,
            "          <button type=\"button\" class=\"btn\" id=\"zoom-out\" aria-label=\"缩小视图\">−</button>"
        );
        let _ = writeln!(
            &mut html,
            "          <span id=\"zoom-label\" class=\"pill\">100%</span>"
        );
        let _ = writeln!(
            &mut html,
            "          <button type=\"button\" class=\"btn\" id=\"zoom-in\" aria-label=\"放大视图\">+</button>"
        );
        let _ = writeln!(
            &mut html,
            "          <button type=\"button\" class=\"btn\" id=\"zoom-reset\" aria-label=\"重置缩放比例\">适应</button>"
        );
        let _ = writeln!(&mut html, "        </div>");
    }
    let _ = writeln!(&mut html, "      </div>");
    let _ = writeln!(&mut html, "      <div id=\"media-stage\" class=\"stage\">");
    if !is_encrypted {
        if safe_media_url.is_empty() {
            let _ = writeln!(
                &mut html,
                "        <p class=\"gate-desc\">媒体地址无效，已安全拦截。</p>"
            );
        } else if media_kind == "video" {
            let _ = writeln!(
                &mut html,
                "        <video id=\"share-video\" controls playsinline preload=\"metadata\" src=\"{esc_media_url}\"></video>"
            );
        } else {
            let _ = writeln!(
                &mut html,
                "        <img id=\"share-image\" src=\"{esc_media_url}\" alt=\"{esc_title}\" />"
            );
        }
    }
    let _ = writeln!(&mut html, "      </div>");
    let _ = writeln!(
        &mut html,
        "      <div id=\"share-note\" class=\"share-note hidden\"></div>"
    );
    let _ = writeln!(&mut html, "    </section>");

    // Optional comment webhook card
    if !safe_webhook.is_empty() {
        let _ = writeln!(
            &mut html,
            "    <section id=\"comment-card\" class=\"comment-card{viewer_hidden}\" aria-label=\"访客批注\">"
        );
        let _ = writeln!(&mut html, "      <h3>添加访客批注</h3>");
        let _ = writeln!(&mut html, "      <form id=\"comment-form\" class=\"comment-row\">");
        let _ = writeln!(
            &mut html,
            "        <input id=\"comment-author\" class=\"field\" type=\"text\" maxlength=\"40\" placeholder=\"您的署名（可选）\" aria-label=\"批注署名\" />"
        );
        let _ = writeln!(
            &mut html,
            "        <input id=\"comment-body\" class=\"field\" type=\"text\" maxlength=\"500\" placeholder=\"输入反馈或修改建议…\" aria-label=\"批注内容\" required />"
        );
        let _ = writeln!(
            &mut html,
            "        <button id=\"comment-submit\" class=\"btn primary\" type=\"submit\" aria-label=\"发送批注\">发送批注</button>"
        );
        let _ = writeln!(&mut html, "      </form>");
        let _ = writeln!(
            &mut html,
            "      <div id=\"comment-status\" class=\"comment-status\" role=\"status\"></div>"
        );
        let _ = writeln!(&mut html, "    </section>");
    }

    let _ = writeln!(&mut html, "  </main>");
    let _ = writeln!(&mut html, "  <footer>由 {esc_brand} 安全生成</footer>");

    // Self-contained interactive viewer, expiry checker, local decryption, and comment post script
    let _ = writeln!(&mut html, "  <script>");
    let _ = writeln!(&mut html, "    (function () {{");
    let _ = writeln!(&mut html, "      var CFG = {safe_config_literal};");
    let _ = writeln!(&mut html, "      var zoom = 1;");
    let _ = writeln!(&mut html, "      var expiredGate = document.getElementById('expired-gate');");
    let _ = writeln!(&mut html, "      var passwordGate = document.getElementById('password-gate');");
    let _ = writeln!(&mut html, "      var viewerCard = document.getElementById('viewer-card');");
    let _ = writeln!(&mut html, "      var commentCard = document.getElementById('comment-card');");
    let _ = writeln!(&mut html, "      var mediaStage = document.getElementById('media-stage');");
    let _ = writeln!(&mut html, "      var shareNote = document.getElementById('share-note');");
    let _ = writeln!(&mut html, "      var downloadBtn = document.getElementById('download-btn');");
    let _ = writeln!(&mut html, "      var expiryPill = document.getElementById('expiry-pill');");
    let _ = writeln!(&mut html, "      var zoomLabel = document.getElementById('zoom-label');");
    let _ = writeln!(&mut html, "      function isSafeUrl(u) {{");
    let _ = writeln!(&mut html, "        if (typeof u !== 'string') return false;");
    let _ = writeln!(&mut html, "        var s = u.trim();");
    let _ = writeln!(&mut html, "        if (!s || /[\\u0000-\\u001f]/.test(s)) return false;");
    let _ = writeln!(&mut html, "        var low = s.toLowerCase();");
    let _ = writeln!(&mut html, "        if (low.indexOf('https://') === 0 || low.indexOf('http://') === 0) return true;");
    let _ = writeln!(&mut html, "        if (low.indexOf('data:image/') === 0 && low.indexOf('data:image/svg') !== 0) return true;");
    let _ = writeln!(&mut html, "        if (low.indexOf('data:video/') === 0) return true;");
    let _ = writeln!(&mut html, "        return (s.indexOf('./') === 0 || s.indexOf('/') === 0) && s.indexOf('..') === -1;");
    let _ = writeln!(&mut html, "      }}");
    let _ = writeln!(&mut html, "      function applyZoom(next) {{");
    let _ = writeln!(&mut html, "        zoom = Math.max(0.25, Math.min(4, Math.round(next * 100) / 100));");
    let _ = writeln!(&mut html, "        var img = document.getElementById('share-image');");
    let _ = writeln!(&mut html, "        if (img) {{");
    let _ = writeln!(&mut html, "          img.style.transform = zoom === 1 ? '' : 'scale(' + zoom + ')';");
    let _ = writeln!(&mut html, "          img.classList.toggle('zoomed', zoom > 1);");
    let _ = writeln!(&mut html, "        }}");
    let _ = writeln!(&mut html, "        if (zoomLabel) zoomLabel.textContent = Math.round(zoom * 100) + '%';");
    let _ = writeln!(&mut html, "      }}");
    let _ = writeln!(&mut html, "      function bindImageZoom() {{");
    let _ = writeln!(&mut html, "        var img = document.getElementById('share-image');");
    let _ = writeln!(&mut html, "        if (img && !img.dataset.bound) {{");
    let _ = writeln!(&mut html, "          img.dataset.bound = '1';");
    let _ = writeln!(&mut html, "          img.addEventListener('click', function () {{ applyZoom(zoom > 1 ? 1 : 2); }});");
    let _ = writeln!(&mut html, "        }}");
    let _ = writeln!(&mut html, "      }}");
    let _ = writeln!(&mut html, "      var zi = document.getElementById('zoom-in');");
    let _ = writeln!(&mut html, "      var zo = document.getElementById('zoom-out');");
    let _ = writeln!(&mut html, "      var zr = document.getElementById('zoom-reset');");
    let _ = writeln!(&mut html, "      if (zi) zi.addEventListener('click', function () {{ applyZoom(zoom + 0.25); }});");
    let _ = writeln!(&mut html, "      if (zo) zo.addEventListener('click', function () {{ applyZoom(zoom - 0.25); }});");
    let _ = writeln!(&mut html, "      if (zr) zr.addEventListener('click', function () {{ applyZoom(1); }});");
    let _ = writeln!(&mut html, "      bindImageZoom();");
    let _ = writeln!(&mut html, "      function showExpired() {{");
    let _ = writeln!(&mut html, "        if (expiredGate) expiredGate.classList.remove('hidden');");
    let _ = writeln!(&mut html, "        if (passwordGate) passwordGate.classList.add('hidden');");
    let _ = writeln!(&mut html, "        if (viewerCard) viewerCard.classList.add('hidden');");
    let _ = writeln!(&mut html, "        if (commentCard) commentCard.classList.add('hidden');");
    let _ = writeln!(&mut html, "        if (downloadBtn) downloadBtn.classList.add('hidden');");
    let _ = writeln!(&mut html, "        if (expiryPill) expiryPill.textContent = '已过期';");
    let _ = writeln!(&mut html, "      }}");
    let _ = writeln!(&mut html, "      function checkExpiry() {{");
    let _ = writeln!(&mut html, "        if (!CFG.expiresAtEpochMs || CFG.expiresAtEpochMs <= 0) return false;");
    let _ = writeln!(&mut html, "        var remain = CFG.expiresAtEpochMs - Date.now();");
    let _ = writeln!(&mut html, "        if (remain <= 0) {{ showExpired(); return true; }}");
    let _ = writeln!(&mut html, "        if (expiryPill) {{");
    let _ = writeln!(&mut html, "          var totalSec = Math.floor(remain / 1000);");
    let _ = writeln!(&mut html, "          var d = Math.floor(totalSec / 86400);");
    let _ = writeln!(&mut html, "          var h = Math.floor((totalSec % 86400) / 3600);");
    let _ = writeln!(&mut html, "          var m = Math.floor((totalSec % 3600) / 60);");
    let _ = writeln!(&mut html, "          var s = totalSec % 60;");
    let _ = writeln!(&mut html, "          expiryPill.textContent = d > 0 ? ('剩余 ' + d + ' 天 ' + h + ' 小时') : ('剩余 ' + h + ' 小时 ' + m + ' 分 ' + s + ' 秒');");
    let _ = writeln!(&mut html, "        }}");
    let _ = writeln!(&mut html, "        return false;");
    let _ = writeln!(&mut html, "      }}");
    let _ = writeln!(&mut html, "      if (CFG.expiresAtEpochMs > 0) {{");
    let _ = writeln!(&mut html, "        if (!checkExpiry()) {{ window.setInterval(checkExpiry, 1000); }}");
    let _ = writeln!(&mut html, "      }}");
    let _ = writeln!(&mut html, "      function b64ToBytes(b64) {{");
    let _ = writeln!(&mut html, "        var bin = window.atob(b64);");
    let _ = writeln!(&mut html, "        var arr = new Uint8Array(bin.length);");
    let _ = writeln!(&mut html, "        for (var i = 0; i < bin.length; i++) arr[i] = bin.charCodeAt(i);");
    let _ = writeln!(&mut html, "        return arr;");
    let _ = writeln!(&mut html, "      }}");
    let _ = writeln!(&mut html, "      function mountMedia(url, kind, note) {{");
    let _ = writeln!(&mut html, "        if (!mediaStage) return;");
    let _ = writeln!(&mut html, "        mediaStage.innerHTML = '';");
    let _ = writeln!(&mut html, "        if (!isSafeUrl(url)) {{");
    let _ = writeln!(&mut html, "          var p = document.createElement('p');");
    let _ = writeln!(&mut html, "          p.className = 'gate-desc';");
    let _ = writeln!(&mut html, "          p.textContent = '媒体地址无效，已安全拦截。';");
    let _ = writeln!(&mut html, "          mediaStage.appendChild(p);");
    let _ = writeln!(&mut html, "          return;");
    let _ = writeln!(&mut html, "        }}");
    let _ = writeln!(&mut html, "        if (kind === 'video') {{");
    let _ = writeln!(&mut html, "          var v = document.createElement('video');");
    let _ = writeln!(&mut html, "          v.id = 'share-video'; v.controls = true; v.playsInline = true; v.preload = 'metadata'; v.src = url;");
    let _ = writeln!(&mut html, "          mediaStage.appendChild(v);");
    let _ = writeln!(&mut html, "        }} else {{");
    let _ = writeln!(&mut html, "          var im = document.createElement('img');");
    let _ = writeln!(&mut html, "          im.id = 'share-image'; im.src = url; im.alt = CFG.title || '分享内容';");
    let _ = writeln!(&mut html, "          mediaStage.appendChild(im);");
    let _ = writeln!(&mut html, "          bindImageZoom();");
    let _ = writeln!(&mut html, "        }}");
    let _ = writeln!(&mut html, "        if (downloadBtn && CFG.allowDownload) {{");
    let _ = writeln!(&mut html, "          downloadBtn.setAttribute('href', url);");
    let _ = writeln!(&mut html, "          downloadBtn.classList.remove('hidden');");
    let _ = writeln!(&mut html, "        }}");
    let _ = writeln!(&mut html, "        if (shareNote && typeof note === 'string' && note.trim()) {{");
    let _ = writeln!(&mut html, "          shareNote.textContent = note.trim();");
    let _ = writeln!(&mut html, "          shareNote.classList.remove('hidden');");
    let _ = writeln!(&mut html, "        }}");
    let _ = writeln!(&mut html, "      }}");
    let _ = writeln!(&mut html, "      var unlockForm = document.getElementById('unlock-form');");
    let _ = writeln!(&mut html, "      if (unlockForm && CFG.encrypted) {{");
    let _ = writeln!(&mut html, "        unlockForm.addEventListener('submit', function (ev) {{");
    let _ = writeln!(&mut html, "          ev.preventDefault();");
    let _ = writeln!(&mut html, "          if (checkExpiry()) return;");
    let _ = writeln!(&mut html, "          var inp = document.getElementById('unlock-input');");
    let _ = writeln!(&mut html, "          var errEl = document.getElementById('unlock-err');");
    let _ = writeln!(&mut html, "          var btn = document.getElementById('unlock-btn');");
    let _ = writeln!(&mut html, "          var pwd = inp ? inp.value : '';");
    let _ = writeln!(&mut html, "          if (!pwd) return;");
    let _ = writeln!(&mut html, "          if (!window.crypto || !window.crypto.subtle) {{");
    let _ = writeln!(&mut html, "            if (errEl) errEl.textContent = '当前环境不支持本地解密，请通过 HTTPS 链接访问。';");
    let _ = writeln!(&mut html, "            return;");
    let _ = writeln!(&mut html, "          }}");
    let _ = writeln!(&mut html, "          if (errEl) errEl.textContent = '';");
    let _ = writeln!(&mut html, "          if (btn) btn.disabled = true;");
    let _ = writeln!(&mut html, "          var enc = new TextEncoder();");
    let _ = writeln!(&mut html, "          window.crypto.subtle.importKey('raw', enc.encode(pwd), 'PBKDF2', false, ['deriveKey'])");
    let _ = writeln!(&mut html, "            .then(function (baseKey) {{");
    let _ = writeln!(&mut html, "              return window.crypto.subtle.deriveKey({{ name: 'PBKDF2', salt: b64ToBytes(CFG.saltB64), iterations: 120000, hash: 'SHA-256' }}, baseKey, {{ name: 'AES-GCM', length: 256 }}, false, ['decrypt']);");
    let _ = writeln!(&mut html, "            }})");
    let _ = writeln!(&mut html, "            .then(function (aesKey) {{");
    let _ = writeln!(&mut html, "              return window.crypto.subtle.decrypt({{ name: 'AES-GCM', iv: b64ToBytes(CFG.ivB64) }}, aesKey, b64ToBytes(CFG.encryptedPayloadB64));");
    let _ = writeln!(&mut html, "            }})");
    let _ = writeln!(&mut html, "            .then(function (plainBuf) {{");
    let _ = writeln!(&mut html, "              var decoded = new TextDecoder().decode(plainBuf);");
    let _ = writeln!(&mut html, "              var payload = JSON.parse(decoded);");
    let _ = writeln!(&mut html, "              mountMedia(payload.mediaUrl || '', payload.mediaKind || CFG.mediaKind, payload.note || '');");
    let _ = writeln!(&mut html, "              if (passwordGate) passwordGate.classList.add('hidden');");
    let _ = writeln!(&mut html, "              if (viewerCard) viewerCard.classList.remove('hidden');");
    let _ = writeln!(&mut html, "              if (commentCard) commentCard.classList.remove('hidden');");
    let _ = writeln!(&mut html, "            }})");
    let _ = writeln!(&mut html, "            .catch(function () {{");
    let _ = writeln!(&mut html, "              if (errEl) errEl.textContent = '访问密码不正确，请检查后重试。';");
    let _ = writeln!(&mut html, "            }})");
    let _ = writeln!(&mut html, "            .finally(function () {{");
    let _ = writeln!(&mut html, "              if (btn) btn.disabled = false;");
    let _ = writeln!(&mut html, "            }});");
    let _ = writeln!(&mut html, "        }});");
    let _ = writeln!(&mut html, "      }}");
    let _ = writeln!(&mut html, "      var commentForm = document.getElementById('comment-form');");
    let _ = writeln!(&mut html, "      if (commentForm && CFG.commentWebhookUrl) {{");
    let _ = writeln!(&mut html, "        commentForm.addEventListener('submit', function (ev) {{");
    let _ = writeln!(&mut html, "          ev.preventDefault();");
    let _ = writeln!(&mut html, "          var authorEl = document.getElementById('comment-author');");
    let _ = writeln!(&mut html, "          var bodyEl = document.getElementById('comment-body');");
    let _ = writeln!(&mut html, "          var statusEl = document.getElementById('comment-status');");
    let _ = writeln!(&mut html, "          var submitEl = document.getElementById('comment-submit');");
    let _ = writeln!(&mut html, "          var text = bodyEl ? bodyEl.value.trim() : '';");
    let _ = writeln!(&mut html, "          if (!text) return;");
    let _ = writeln!(&mut html, "          if (submitEl) submitEl.disabled = true;");
    let _ = writeln!(&mut html, "          if (statusEl) statusEl.textContent = '正在发送批注…';");
    let _ = writeln!(&mut html, "          window.fetch(CFG.commentWebhookUrl, {{");
    let _ = writeln!(&mut html, "            method: 'POST',");
    let _ = writeln!(&mut html, "            headers: {{ 'Content-Type': 'application/json' }},");
    let _ = writeln!(&mut html, "            body: JSON.stringify({{ title: CFG.title, author: authorEl ? authorEl.value.trim() : '', comment: text, pageUrl: window.location.href, createdAt: Date.now() }})");
    let _ = writeln!(&mut html, "          }})");
    let _ = writeln!(&mut html, "            .then(function (resp) {{");
    let _ = writeln!(&mut html, "              if (!resp.ok) throw new Error('HTTP ' + resp.status);");
    let _ = writeln!(&mut html, "              if (bodyEl) bodyEl.value = '';");
    let _ = writeln!(&mut html, "              if (statusEl) statusEl.textContent = '批注已发送，感谢您的反馈。';");
    let _ = writeln!(&mut html, "            }})");
    let _ = writeln!(&mut html, "            .catch(function () {{");
    let _ = writeln!(&mut html, "              if (statusEl) statusEl.textContent = '发送失败，请稍后重试。';");
    let _ = writeln!(&mut html, "            }})");
    let _ = writeln!(&mut html, "            .finally(function () {{");
    let _ = writeln!(&mut html, "              if (submitEl) submitEl.disabled = false;");
    let _ = writeln!(&mut html, "            }});");
    let _ = writeln!(&mut html, "        }});");
    let _ = writeln!(&mut html, "      }}");
    let _ = writeln!(&mut html, "    }})();");
    let _ = writeln!(&mut html, "  </script>");
    let _ = writeln!(&mut html, "</body>");
    let _ = writeln!(&mut html, "</html>");
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_opts() -> SharePageOptions {
        SharePageOptions {
            title: "界面评审截图".to_string(),
            brand_name: "瞬贴 PinShot".to_string(),
            media_url: "https://cdn.example.com/share/demo.png".to_string(),
            media_kind: "image".to_string(),
            width: 1920,
            height: 1080,
            password_hint: String::new(),
            encrypted_payload_b64: String::new(),
            salt_b64: String::new(),
            iv_b64: String::new(),
            expires_at_epoch_ms: 0,
            allow_download: true,
            comment_webhook_url: String::new(),
        }
    }

    #[test]
    fn escapes_xss_payloads_and_blocks_unsafe_urls() {
        let mut opts = sample_opts();
        opts.title = "评审 <script>alert(1)</script> & \"说明\"".to_string();
        opts.brand_name = "Brand</script><img onerror=alert(2)>".to_string();
        opts.media_url = "javascript:alert('xss')".to_string();
        opts.comment_webhook_url = "javascript:fetch('/steal')".to_string();

        let html = render_branded_share_html(&opts);

        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("Brand</script><img"));
        assert!(!html.contains("javascript:alert"));
        assert!(!html.contains("javascript:fetch"));
        assert!(html.contains("媒体地址无效，已安全拦截"));
        assert!(!html.contains("id=\"comment-form\""));
    }

    #[test]
    fn renders_password_gate_and_hides_plaintext_media_when_encrypted() {
        let mut opts = sample_opts();
        opts.password_hint = "内部项目缩写".to_string();
        opts.encrypted_payload_b64 = "ZW5jcnlwdGVkX3BheWxvYWQ=".to_string();
        opts.salt_b64 = "c2FsdF8xNl9ieXRlcw==".to_string();
        opts.iv_b64 = "aXZfMTJfYnl0ZXM=".to_string();

        let html = render_branded_share_html(&opts);

        assert!(html.contains("id=\"password-gate\" class=\"gate-card\""));
        assert!(html.contains("id=\"viewer-card\" class=\"viewer-shell hidden\""));
        assert!(html.contains("密码提示：内部项目缩写"));
        assert!(html.contains("ZW5jcnlwdGVkX3BheWxvYWQ="));
        assert!(html.contains("PBKDF2"));
        assert!(html.contains("AES-GCM"));
        // Plaintext media_url must never leak into encrypted share pages
        assert!(!html.contains("https://cdn.example.com/share/demo.png"));
    }

    #[test]
    fn embeds_expiration_timestamp_and_lock_screen() {
        let mut opts = sample_opts();
        opts.expires_at_epoch_ms = 1_893_456_000_000;

        let html = render_branded_share_html(&opts);

        assert!(html.contains("id=\"expired-gate\""));
        assert!(html.contains("此分享链接已过期"));
        assert!(html.contains("data-expires-ms=\"1893456000000\""));
        assert!(html.contains("\"expiresAtEpochMs\":1893456000000"));
    }

    #[test]
    fn renders_video_vs_image_download_and_comment_webhook() {
        let mut video_opts = sample_opts();
        video_opts.media_url = "https://cdn.example.com/share/clip.mp4".to_string();
        video_opts.media_kind = "video".to_string();
        video_opts.allow_download = false;
        video_opts.comment_webhook_url = "https://hooks.example.com/pinshot/comments".to_string();

        let video_html = render_branded_share_html(&video_opts);
        assert!(video_html.contains("<video id=\"share-video\""));
        assert!(video_html.contains("视频预览"));
        assert!(!video_html.contains("id=\"zoom-in\""));
        assert!(!video_html.contains("id=\"download-btn\""));
        assert!(video_html.contains("id=\"comment-form\""));
        assert!(video_html.contains("https://hooks.example.com/pinshot/comments"));

        let image_html = render_branded_share_html(&sample_opts());
        assert!(image_html.contains("<img id=\"share-image\""));
        assert!(image_html.contains("id=\"zoom-in\""));
        assert!(image_html.contains("id=\"download-btn\""));
        assert!(!image_html.contains("id=\"comment-form\""));
    }

    #[test]
    fn validates_official_share_short_ids_and_folder_slugs() {
        assert_eq!(
            sanitize_share_short_id("Abc_123-XYZ").as_deref(),
            Ok("Abc_123-XYZ")
        );
        assert!(sanitize_share_short_id("short").is_err());
        assert!(sanitize_share_short_id("../etc/passwd").is_err());

        assert_eq!(sanitize_share_folder_slug("  "), Ok(None));
        assert_eq!(
            sanitize_share_folder_slug("design-team_2026"),
            Ok(Some("design-team_2026".to_string()))
        );
        assert!(sanitize_share_folder_slug("a").is_err());
        assert!(sanitize_share_folder_slug("team/sub").is_err());
    }
}
