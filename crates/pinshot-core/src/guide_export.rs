//! Pure-Rust operation guide (SOP manual) renderer for self-contained HTML5 and Markdown output.

use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideStepRenderInput {
    pub step_number: u32,
    pub title: String,
    pub note: String,
    pub image_src: String,
    pub width: u32,
    pub height: u32,
}

/// Escapes HTML special characters (`&`, `<`, `>`, `"`, `'`) to prevent markup/XSS injection.
pub fn escape_html_text(raw: &str) -> String {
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

fn sanitize_guide_image_src(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let is_safe_data_image =
        lower.starts_with("data:image/") && !lower.starts_with("data:image/svg");
    let is_safe_http = lower.starts_with("https://") || lower.starts_with("http://");
    let is_safe_relative = trimmed.starts_with("./") && !trimmed.contains("..");

    if is_safe_data_image || is_safe_http || is_safe_relative {
        Some(trimmed)
    } else {
        None
    }
}

/// Renders a polished, print-friendly, self-contained HTML5 operation guide with header,
/// step count badge, clickable table of contents, numbered step cards, and sanitized images.
pub fn render_operation_guide_html(
    doc_title: &str,
    subtitle: &str,
    generated_date: &str,
    steps: &[GuideStepRenderInput],
) -> String {
    let title_clean = if doc_title.trim().is_empty() {
        "操作指南"
    } else {
        doc_title.trim()
    };
    let subtitle_clean = subtitle.trim();
    let date_clean = generated_date.trim();

    let esc_title = escape_html_text(title_clean);
    let esc_subtitle = escape_html_text(subtitle_clean);
    let esc_date = escape_html_text(date_clean);

    let mut html = String::with_capacity(4096 + steps.len() * 512);
    let _ = writeln!(&mut html, "<!DOCTYPE html>");
    let _ = writeln!(&mut html, "<html lang=\"zh-CN\">");
    let _ = writeln!(&mut html, "<head>");
    let _ = writeln!(&mut html, "  <meta charset=\"UTF-8\" />");
    let _ = writeln!(
        &mut html,
        "  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" />"
    );
    let _ = writeln!(&mut html, "  <title>{esc_title}</title>");
    let _ = writeln!(&mut html, "  <style>");
    let _ = writeln!(
        &mut html,
        "    :root {{ --bg:#f8fafc; --card:#ffffff; --ink:#0f172a; --muted:#475569; --line:#e2e8f0; --brand:#0850e0; --brand-soft:#eff6ff; }}"
    );
    let _ = writeln!(&mut html, "    * {{ box-sizing: border-box; }}");
    let _ = writeln!(
        &mut html,
        "    body {{ margin:0; padding:32px 16px 48px; background:var(--bg); color:var(--ink); font-family:-apple-system,BlinkMacSystemFont,'Segoe UI','PingFang SC','Microsoft YaHei',sans-serif; line-height:1.65; }}"
    );
    let _ = writeln!(&mut html, "    .page {{ max-width:920px; margin:0 auto; }}");
    let _ = writeln!(
        &mut html,
        "    .hero {{ background:var(--card); border:1px solid var(--line); border-radius:16px; padding:28px 32px; box-shadow:0 6px 24px rgba(15,23,42,.05); margin-bottom:20px; }}"
    );
    let _ = writeln!(&mut html, "    .hero h1 {{ margin:0 0 8px; font-size:28px; line-height:1.3; }}");
    let _ = writeln!(&mut html, "    .subtitle {{ margin:0 0 14px; color:var(--muted); font-size:15px; }}");
    let _ = writeln!(&mut html, "    .meta {{ display:flex; flex-wrap:wrap; gap:10px; align-items:center; font-size:13px; color:var(--muted); }}");
    let _ = writeln!(
        &mut html,
        "    .pill {{ display:inline-flex; align-items:center; padding:3px 10px; border-radius:999px; background:var(--brand-soft); color:var(--brand); font-weight:600; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .toc {{ background:var(--card); border:1px solid var(--line); border-radius:14px; padding:18px 24px; margin-bottom:24px; }}"
    );
    let _ = writeln!(&mut html, "    .toc-title {{ margin:0 0 10px; font-size:14px; font-weight:700; color:var(--muted); }}");
    let _ = writeln!(&mut html, "    .toc-list {{ list-style:none; margin:0; padding:0; display:grid; grid-template-columns:repeat(auto-fill,minmax(240px,1fr)); gap:8px 16px; }}");
    let _ = writeln!(&mut html, "    .toc-list a {{ color:var(--ink); text-decoration:none; font-size:14px; display:flex; gap:8px; align-items:baseline; }}");
    let _ = writeln!(&mut html, "    .toc-list a:hover {{ color:var(--brand); }}");
    let _ = writeln!(&mut html, "    .toc-num {{ color:var(--brand); font-weight:700; font-variant-numeric:tabular-nums; }}");
    let _ = writeln!(
        &mut html,
        "    .step-card {{ background:var(--card); border:1px solid var(--line); border-radius:16px; padding:24px 28px; margin-bottom:20px; box-shadow:0 4px 16px rgba(15,23,42,.04); page-break-inside:avoid; break-inside:avoid; }}"
    );
    let _ = writeln!(&mut html, "    .step-head {{ display:flex; flex-wrap:wrap; align-items:center; gap:12px; margin-bottom:12px; }}");
    let _ = writeln!(
        &mut html,
        "    .step-badge {{ background:var(--brand); color:#fff; font-size:12px; font-weight:700; padding:4px 10px; border-radius:8px; letter-spacing:.03em; }}"
    );
    let _ = writeln!(&mut html, "    .step-title {{ margin:0; font-size:19px; line-height:1.35; flex:1; }}");
    let _ = writeln!(&mut html, "    .step-dim {{ font-size:12px; color:var(--muted); }}");
    let _ = writeln!(
        &mut html,
        "    .step-note {{ margin:0 0 14px; color:#334155; font-size:15px; background:#f8fafc; border-left:3px solid var(--brand); padding:10px 14px; border-radius:0 8px 8px 0; }}"
    );
    let _ = writeln!(
        &mut html,
        "    .step-figure {{ margin:0; border:1px solid var(--line); border-radius:12px; overflow:hidden; background:#0f172a08; text-align:center; }}"
    );
    let _ = writeln!(&mut html, "    .step-figure img {{ display:block; max-width:100%; height:auto; margin:0 auto; }}");
    let _ = writeln!(&mut html, "    .step-img-missing {{ padding:24px; color:#991b1b; background:#fef2f2; font-size:13px; }}");
    let _ = writeln!(&mut html, "    footer {{ text-align:center; color:var(--muted); font-size:12px; margin-top:28px; }}");
    let _ = writeln!(
        &mut html,
        "    @media print {{ body {{ background:#fff; padding:0; }} .hero,.toc,.step-card {{ box-shadow:none; }} }}"
    );
    let _ = writeln!(&mut html, "  </style>");
    let _ = writeln!(&mut html, "</head>");
    let _ = writeln!(&mut html, "<body>");
    let _ = writeln!(&mut html, "  <main class=\"page\">");
    let _ = writeln!(&mut html, "    <header class=\"hero\">");
    let _ = writeln!(&mut html, "      <h1>{esc_title}</h1>");
    if !esc_subtitle.is_empty() {
        let _ = writeln!(&mut html, "      <p class=\"subtitle\">{esc_subtitle}</p>");
    }
    let _ = writeln!(&mut html, "      <div class=\"meta\">");
    let _ = writeln!(
        &mut html,
        "        <span class=\"pill\">共 {} 步</span>",
        steps.len()
    );
    if !esc_date.is_empty() {
        let _ = writeln!(&mut html, "        <span>生成日期：{esc_date}</span>");
    }
    let _ = writeln!(&mut html, "      </div>");
    let _ = writeln!(&mut html, "    </header>");

    if !steps.is_empty() {
        let _ = writeln!(&mut html, "    <nav class=\"toc\" aria-label=\"步骤目录\">");
        let _ = writeln!(&mut html, "      <div class=\"toc-title\">步骤目录</div>");
        let _ = writeln!(&mut html, "      <ol class=\"toc-list\">");
        for (idx, step) in steps.iter().enumerate() {
            let num = if step.step_number > 0 {
                step.step_number
            } else {
                (idx + 1) as u32
            };
            let stitle = if step.title.trim().is_empty() {
                format!("步骤 {num}")
            } else {
                step.title.trim().to_string()
            };
            let esc_stitle = escape_html_text(&stitle);
            let _ = writeln!(
                &mut html,
                "        <li><a href=\"#step-{num}\"><span class=\"toc-num\">{num:02}</span><span>{esc_stitle}</span></a></li>"
            );
        }
        let _ = writeln!(&mut html, "      </ol>");
        let _ = writeln!(&mut html, "    </nav>");
    }

    for (idx, step) in steps.iter().enumerate() {
        let num = if step.step_number > 0 {
            step.step_number
        } else {
            (idx + 1) as u32
        };
        let stitle = if step.title.trim().is_empty() {
            format!("步骤 {num}")
        } else {
            step.title.trim().to_string()
        };
        let esc_stitle = escape_html_text(&stitle);

        let _ = writeln!(&mut html, "    <section class=\"step-card\" id=\"step-{num}\">");
        let _ = writeln!(&mut html, "      <div class=\"step-head\">");
        let _ = writeln!(&mut html, "        <span class=\"step-badge\">步骤 {num:02}</span>");
        let _ = writeln!(&mut html, "        <h2 class=\"step-title\">{esc_stitle}</h2>");
        if step.width > 0 && step.height > 0 {
            let _ = writeln!(
                &mut html,
                "        <span class=\"step-dim\">{} × {}</span>",
                step.width, step.height
            );
        }
        let _ = writeln!(&mut html, "      </div>");

        if !step.note.trim().is_empty() {
            let note_html = escape_html_text(step.note.trim())
                .replace("\r\n", "\n")
                .replace('\n', "<br />");
            let _ = writeln!(&mut html, "      <p class=\"step-note\">{note_html}</p>");
        }

        let _ = writeln!(&mut html, "      <figure class=\"step-figure\">");
        if let Some(safe_src) = sanitize_guide_image_src(&step.image_src) {
            let esc_src = escape_html_text(safe_src);
            if step.width > 0 && step.height > 0 {
                let _ = writeln!(
                    &mut html,
                    "        <img src=\"{esc_src}\" alt=\"步骤 {num}：{esc_stitle}\" width=\"{}\" height=\"{}\" loading=\"lazy\" />",
                    step.width, step.height
                );
            } else {
                let _ = writeln!(
                    &mut html,
                    "        <img src=\"{esc_src}\" alt=\"步骤 {num}：{esc_stitle}\" loading=\"lazy\" />"
                );
            }
        } else {
            let _ = writeln!(
                &mut html,
                "        <div class=\"step-img-missing\">图片地址无效，已安全拦截</div>"
            );
        }
        let _ = writeln!(&mut html, "      </figure>");
        let _ = writeln!(&mut html, "    </section>");
    }

    let _ = writeln!(&mut html, "    <footer>由 瞬贴 PinShot 生成</footer>");
    let _ = writeln!(&mut html, "  </main>");
    let _ = writeln!(&mut html, "</body>");
    let _ = writeln!(&mut html, "</html>");
    html
}

/// Renders a clean Markdown SOP operation guide.
pub fn render_operation_guide_markdown(
    doc_title: &str,
    subtitle: &str,
    generated_date: &str,
    steps: &[GuideStepRenderInput],
) -> String {
    let title_clean = if doc_title.trim().is_empty() {
        "操作指南"
    } else {
        doc_title.trim()
    };
    let subtitle_clean = subtitle.trim();
    let date_clean = generated_date.trim();

    let mut md = String::with_capacity(1024 + steps.len() * 256);
    let _ = writeln!(&mut md, "# {title_clean}");
    let _ = writeln!(&mut md);

    if !subtitle_clean.is_empty() {
        let _ = writeln!(&mut md, "> {subtitle_clean}");
    }
    if !date_clean.is_empty() {
        let _ = writeln!(
            &mut md,
            "> 生成日期：{date_clean} · 共 {} 步",
            steps.len()
        );
    } else {
        let _ = writeln!(&mut md, "> 共 {} 步", steps.len());
    }
    let _ = writeln!(&mut md);

    for (idx, step) in steps.iter().enumerate() {
        let num = if step.step_number > 0 {
            step.step_number
        } else {
            (idx + 1) as u32
        };
        let stitle = if step.title.trim().is_empty() {
            format!("步骤 {num}")
        } else {
            step.title.trim().to_string()
        };

        let _ = writeln!(&mut md, "## 步骤 {num}：{stitle}");
        let _ = writeln!(&mut md);

        if !step.note.trim().is_empty() {
            let _ = writeln!(&mut md, "{}", step.note.trim());
            let _ = writeln!(&mut md);
        }

        if let Some(safe_src) = sanitize_guide_image_src(&step.image_src) {
            let safe_alt: String = stitle
                .chars()
                .filter(|c| !matches!(c, '\r' | '\n'))
                .map(|c| match c {
                    '[' => '(',
                    ']' => ')',
                    other => other,
                })
                .collect();
            let safe_md_src = safe_src
                .replace(' ', "%20")
                .replace('(', "%28")
                .replace(')', "%29");
            let _ = writeln!(&mut md, "![步骤 {num}：{safe_alt}]({safe_md_src})");
            let _ = writeln!(&mut md);
        }
    }

    md
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_guide_escapes_xss_blocks_javascript_urls_and_renders_toc_and_cjk() {
        let steps = vec![
            GuideStepRenderInput {
                step_number: 1,
                title: "打开设置 <script>alert(1)</script>".to_string(),
                note: "第一行说明 & 重点\n第二行\"继续\"操作".to_string(),
                image_src: "data:image/png;base64,iVBORw0KGgo=".to_string(),
                width: 1280,
                height: 720,
            },
            GuideStepRenderInput {
                step_number: 2,
                title: "恶意图片拦截测试".to_string(),
                note: "不应渲染脚本链接".to_string(),
                image_src: "javascript:alert('xss')".to_string(),
                width: 800,
                height: 600,
            },
            GuideStepRenderInput {
                step_number: 3,
                title: "相对路径与外链".to_string(),
                note: "".to_string(),
                image_src: "./guide_assets/step_03.png".to_string(),
                width: 640,
                height: 480,
            },
        ];

        let html = render_operation_guide_html(
            "团队入职 <操作手册>",
            "由「瞬贴 PinShot」生成 & 维护",
            "2026-12-08",
            &steps,
        );

        assert!(html.contains("&lt;操作手册&gt;"));
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("第一行说明 &amp; 重点<br />第二行&quot;继续&quot;操作"));
        assert!(html.contains("href=\"#step-1\""));
        assert!(html.contains("href=\"#step-2\""));
        assert!(html.contains("href=\"#step-3\""));
        assert!(html.contains("id=\"step-1\""));
        assert!(html.contains("步骤 01"));
        assert!(html.contains("data:image/png;base64,iVBORw0KGgo="));
        assert!(html.contains("./guide_assets/step_03.png"));
        assert!(!html.contains("javascript:alert"));
        assert!(html.contains("图片地址无效，已安全拦截"));
    }

    #[test]
    fn markdown_guide_formats_steps_notes_and_blocks_unsafe_links() {
        let steps = vec![
            GuideStepRenderInput {
                step_number: 1,
                title: "登录后台[首页]".to_string(),
                note: "点击右上角登录按钮并完成验证。".to_string(),
                image_src: "https://cdn.example.com/pinshot/step_01.png".to_string(),
                width: 1920,
                height: 1080,
            },
            GuideStepRenderInput {
                step_number: 2,
                title: "非法链接过滤".to_string(),
                note: "保留文字说明，忽略非法图片地址。".to_string(),
                image_src: "data:image/svg+xml,<svg onload=alert(1)>".to_string(),
                width: 0,
                height: 0,
            },
        ];

        let md = render_operation_guide_markdown(
            "财务报销操作指南",
            "行政与财务团队专用",
            "2026-12-08",
            &steps,
        );

        assert!(md.starts_with("# 财务报销操作指南\n"));
        assert!(md.contains("> 行政与财务团队专用"));
        assert!(md.contains("> 生成日期：2026-12-08 · 共 2 步"));
        assert!(md.contains("## 步骤 1：登录后台[首页]"));
        assert!(md.contains("![步骤 1：登录后台(首页)](https://cdn.example.com/pinshot/step_01.png)"));
        assert!(md.contains("## 步骤 2：非法链接过滤"));
        assert!(!md.contains("svg+xml"));
    }
}
