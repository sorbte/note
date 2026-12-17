//! Safe, self-contained single-note HTML export.
//!
//! The exported document never contains scripts, never embeds images and never
//! loads remote resources: raw HTML in Markdown is escaped as text, Markdown
//! images are rendered as inert placeholders, links are scheme-checked, and a
//! restrictive Content-Security-Policy is included as defence in depth.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use note_core::model::{Actor, FreshnessStatus, TrustInvalidReason, TrustState};
use note_core::service::{NoteService, ReadResult};

use crate::error::{Result, RuntimeError};
use crate::settings::atomic_write;

/// Export one note as a self-contained HTML file at the exact path `dest`.
/// Parent directories are created as needed.
pub fn export_note_html(note: &NoteService, id: &str, dest: &Path) -> Result<()> {
    export_note_html_path(note, id, dest).map(|_| ())
}

/// Same as [`export_note_html`], returning the final absolute file path (useful
/// for showing the user where the file was written).
pub fn export_note_html_path(note: &NoteService, id: &str, dest: &Path) -> Result<PathBuf> {
    if dest.as_os_str().is_empty() {
        return Err(RuntimeError::new("导出 HTML 失败：目标文件路径为空"));
    }
    if dest.is_dir() {
        return Err(RuntimeError::new(format!(
            "导出 HTML 失败：目标路径是目录，请提供完整文件路径（{}）",
            dest.display()
        )));
    }
    let read = note
        .read_by_id(id)
        .map_err(|err| RuntimeError::new(format!("导出 HTML 失败：读取笔记失败：{err}")))?;
    let html = render_html(&read, note.now());
    atomic_write(dest, html.as_bytes(), false)
        .map_err(|err| RuntimeError::io(format!("写入导出文件失败（{}）", dest.display()), &err))?;
    let final_path = if dest.is_absolute() {
        dest.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(dest))
            .unwrap_or_else(|_| dest.to_path_buf())
    };
    Ok(final_path)
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        push_escaped_char(&mut out, ch);
    }
    out
}

fn push_escaped_char(out: &mut String, ch: char) {
    match ch {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        '\'' => out.push_str("&#x27;"),
        _ => out.push(ch),
    }
}

fn optional_text(value: Option<&str>) -> String {
    match value.map(str::trim) {
        Some(text) if !text.is_empty() => escape_html(text),
        _ => "（未填写）".to_string(),
    }
}

fn actor_label(actor: Option<Actor>) -> &'static str {
    match actor {
        Some(Actor::Human) => "人工（human）",
        Some(Actor::Ai) => "AI（ai）",
        None => "（无）",
    }
}

fn trust_state_label(state: TrustState) -> &'static str {
    match state {
        TrustState::Trusted => "可信（trusted）",
        TrustState::Untrusted => "未信任（untrusted）",
    }
}

fn freshness_label(status: FreshnessStatus) -> &'static str {
    match status {
        FreshnessStatus::Fresh => "有效（fresh）",
        FreshnessStatus::ReviewDue => "待复核（review_due）",
        FreshnessStatus::Unverified => "未核实（unverified）",
        FreshnessStatus::Expired => "已过期（expired）",
        FreshnessStatus::Inactive => "非活跃（inactive）",
    }
}

fn trust_invalid_label(reason: TrustInvalidReason) -> &'static str {
    match reason {
        TrustInvalidReason::BodyChanged => "正文已变化，需重新评审",
        TrustInvalidReason::ReviewFieldsMissing => "缺少完整的信任评审字段",
    }
}

fn render_source(source: &str) -> String {
    let trimmed = source.trim();
    match safe_href(trimmed) {
        Some(href) => format!(
            "<a href=\"{}\" rel=\"noopener noreferrer nofollow\">{}</a>",
            escape_html(&href),
            escape_html(trimmed)
        ),
        None => escape_html(trimmed),
    }
}

/// Render a [`ReadResult`] into a standalone HTML document. `exported_at` is
/// only used for the footer timestamp.
pub fn render_html(read: &ReadResult, exported_at: DateTime<Utc>) -> String {
    let meta = read.metadata.as_ref();
    let title = meta
        .map(|m| m.title.trim())
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| {
            if read.path.trim().is_empty() {
                "未命名笔记"
            } else {
                read.path.as_str()
            }
        });
    let note_id = read
        .id
        .as_deref()
        .or_else(|| meta.map(|m| m.id.as_str()))
        .unwrap_or("（未纳管）");
    let freshness = read.freshness;
    let trust = &read.trust;

    let mut meta_rows = String::new();
    let row = |rows: &mut String, label: &str, value: &str| {
        let _ = write!(rows, "<dt>{}</dt><dd>{}</dd>", escape_html(label), value);
    };
    row(&mut meta_rows, "路径", &escape_html(&read.path));
    row(&mut meta_rows, "笔记 ID", &escape_html(note_id));
    row(
        &mut meta_rows,
        "时效状态",
        &format!(
            "{}（评估日 {}）",
            escape_html(freshness_label(freshness)),
            escape_html(&read.today.to_string())
        ),
    );
    row(
        &mut meta_rows,
        "复核日期 review_after",
        &escape_html(
            &meta
                .and_then(|m| m.review_after)
                .map(|date| date.to_string())
                .unwrap_or_else(|| "未设置".to_string()),
        ),
    );
    row(
        &mut meta_rows,
        "过期日期 expires_at",
        &escape_html(
            &meta
                .and_then(|m| m.expires_at)
                .map(|date| date.to_string())
                .unwrap_or_else(|| "未设置".to_string()),
        ),
    );
    if let Some(meta) = meta {
        row(
            &mut meta_rows,
            "状态 / 类型",
            &format!(
                "{} / {}",
                escape_html(meta.status.as_str()),
                escape_html(meta.kind.as_str())
            ),
        );
        if !meta.tags.is_empty() {
            row(&mut meta_rows, "标签", &escape_html(&meta.tags.join("、")));
        }
    }

    let verified_by = read
        .verified_by
        .or_else(|| meta.and_then(|m| m.verified_by));
    let verified_at = meta
        .and_then(|m| m.verified_at)
        .map(|date| date.to_string())
        .unwrap_or_else(|| "（无）".to_string());
    let verification_basis = meta.and_then(|m| m.verification_basis.as_deref());
    let verified_html = if verified_by.is_none() && meta.and_then(|m| m.verified_at).is_none() {
        "未核实".to_string()
    } else {
        format!(
            "{}；时间：{}；依据：{}",
            escape_html(actor_label(verified_by)),
            escape_html(&verified_at),
            optional_text(verification_basis)
        )
    };
    row(&mut meta_rows, "核实者 verified_by", &verified_html);

    let mut trust_text = format!(
        "有效：{}；声明：{}",
        escape_html(trust_state_label(trust.effective)),
        escape_html(trust_state_label(trust.declared))
    );
    if let Some(reason) = trust.invalid_reason {
        let _ = write!(
            trust_text,
            "；失效原因：{}",
            escape_html(trust_invalid_label(reason))
        );
    }
    let _ = write!(
        trust_text,
        "；评审者：{}；评审时间：{}；评审依据：{}",
        escape_html(actor_label(trust.reviewed_by)),
        escape_html(
            &trust
                .reviewed_at
                .map(|instant| instant.to_rfc3339())
                .unwrap_or_else(|| "（无）".to_string())
        ),
        optional_text(trust.review_basis.as_deref())
    );
    row(&mut meta_rows, "信任评审", &trust_text);

    if let Some(superseded_by) = meta.and_then(|m| m.superseded_by.as_deref()) {
        row(
            &mut meta_rows,
            "被替代为 superseded_by",
            &escape_html(superseded_by),
        );
    }

    let sources = meta.map(|m| m.sources.as_slice()).unwrap_or(&[]);
    let sources_html = if sources.is_empty() {
        "<span class=\"muted\">（无）</span>".to_string()
    } else {
        let mut list = String::from("<ul class=\"sources\">");
        for source in sources {
            list.push_str("<li>");
            list.push_str(&render_source(source));
            list.push_str("</li>");
        }
        list.push_str("</ul>");
        list
    };

    let summary_html = meta
        .and_then(|m| m.summary.as_deref())
        .filter(|summary| !summary.trim().is_empty())
        .map(|summary| format!("<p class=\"summary\">{}</p>", escape_html(summary)))
        .unwrap_or_default();

    let body_html = render_markdown(&read.body);

    let mut html = String::new();
    html.push_str("<!DOCTYPE html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    html.push_str("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src 'none'; media-src 'none'; font-src 'none'; frame-src 'none'; object-src 'none'; connect-src 'none'; base-uri 'none'; form-action 'none'\">\n");
    html.push_str("<meta name=\"referrer\" content=\"no-referrer\">\n");
    html.push_str("<title>");
    html.push_str(&escape_html(title));
    html.push_str("</title>\n<style>\n");
    html.push_str(STYLE);
    html.push_str("</style>\n</head>\n<body>\n<main class=\"note\">\n<header>\n<h1>");
    html.push_str(&escape_html(title));
    html.push_str("</h1>\n<div class=\"badges\"><span class=\"badge freshness\">时效：");
    html.push_str(&escape_html(freshness_label(freshness)));
    html.push_str("</span><span class=\"badge trust\">信任：");
    html.push_str(&escape_html(trust_state_label(trust.effective)));
    html.push_str("</span><span class=\"badge verified\">核实者：");
    html.push_str(&escape_html(actor_label(verified_by)));
    html.push_str("</span></div>\n");
    html.push_str(&summary_html);
    html.push_str("\n</header>\n<section class=\"meta\" aria-label=\"元数据\">\n<dl>");
    html.push_str(&meta_rows);
    html.push_str("<dt>来源 sources</dt><dd>");
    html.push_str(&sources_html);
    html.push_str("</dd></dl>\n</section>\n<article class=\"content\">\n");
    html.push_str(&body_html);
    html.push_str("</article>\n<footer>由 note 导出于 ");
    html.push_str(&escape_html(&exported_at.to_rfc3339()));
    html.push_str("。本文件自包含：正文中的原始 HTML 已按文本转义，不包含脚本，也不会自动加载远程资源。</footer>\n</main>\n</body>\n</html>\n");
    html
}

const STYLE: &str = r#"
:root { color-scheme: light dark; }
* { box-sizing: border-box; }
body { margin: 0; background: #f5f5f2; color: #1d1d1f; font-family: -apple-system, "Segoe UI", "Noto Sans CJK SC", "Microsoft YaHei", sans-serif; line-height: 1.65; }
main.note { max-width: 860px; margin: 2rem auto; padding: 2rem 2.5rem; background: #ffffff; border-radius: 12px; box-shadow: 0 2px 16px rgba(0,0,0,.08); }
h1 { margin: 0 0 .75rem; font-size: 1.9rem; line-height: 1.25; }
.badges { display: flex; flex-wrap: wrap; gap: .4rem; margin-bottom: 1rem; }
.badge { display: inline-block; padding: .12rem .55rem; border-radius: 999px; font-size: .8rem; background: #eef1f5; border: 1px solid #d7dce3; }
.summary { color: #444; margin: .4rem 0 0; }
section.meta { border: 1px solid #e2e5ea; background: #fafbfc; border-radius: 8px; padding: .75rem 1rem; margin: 1.25rem 0; font-size: .9rem; }
section.meta dl { display: grid; grid-template-columns: max-content 1fr; gap: .25rem .9rem; margin: 0; }
section.meta dt { color: #555; font-weight: 600; }
section.meta dd { margin: 0; overflow-wrap: anywhere; }
.muted { color: #777; }
ul.sources { margin: 0; padding-left: 1.1rem; }
article.content { font-size: 1rem; overflow-wrap: anywhere; }
article.content h1, article.content h2, article.content h3, article.content h4, article.content h5, article.content h6 { margin: 1.4rem 0 .5rem; line-height: 1.3; }
article.content p { margin: .6rem 0; }
article.content pre { background: #f2f4f7; border-radius: 6px; padding: .8rem 1rem; overflow-x: auto; }
article.content code { font-family: "Cascadia Code", Consolas, "SF Mono", monospace; font-size: .92em; background: #f2f4f7; border-radius: 4px; padding: .08rem .3rem; }
article.content pre code { padding: 0; background: transparent; }
article.content blockquote { margin: .8rem 0; padding: .2rem 1rem; border-left: 4px solid #c7ced8; color: #444; background: #fafbfc; }
article.content ul, article.content ol { margin: .5rem 0; padding-left: 1.5rem; }
article.content hr { border: 0; border-top: 1px solid #d9dee5; margin: 1.2rem 0; }
article.content a { color: #0b5cad; }
.blocked-image, .image-source, .blocked-link { color: #8a5a00; background: #fff6e0; border-radius: 4px; padding: 0 .25rem; font-size: .92em; }
footer { margin-top: 2rem; padding-top: .9rem; border-top: 1px solid #e2e5ea; color: #777; font-size: .8rem; }
@media (prefers-color-scheme: dark) {
  body { background: #14161a; color: #e6e8eb; }
  main.note { background: #1d2026; box-shadow: none; }
  .badge { background: #2a2f38; border-color: #3a414c; }
  .summary { color: #b9bec6; }
  section.meta { background: #22262d; border-color: #343a44; }
  section.meta dt { color: #aeb5bf; }
  article.content pre, article.content code { background: #272c35; }
  article.content blockquote { background: #22262d; color: #b9bec6; border-left-color: #48505c; }
  article.content a { color: #7db7ff; }
  footer { border-top-color: #343a44; color: #9aa1ab; }
  .blocked-image, .image-source, .blocked-link { color: #ffd58a; background: #3a2f13; }
}
"#;

// ---------------------------------------------------------------------------
// Minimal, safe Markdown rendering
// ---------------------------------------------------------------------------

fn render_markdown(markdown: &str) -> String {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut out = String::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let mut quote: Vec<&str> = Vec::new();
    let mut list: Option<&'static str> = None;
    let mut index = 0;

    while index < lines.len() {
        let line = lines[index];
        if let Some((fence_char, fence_len)) = opening_fence(line) {
            flush_paragraph(&mut paragraph, &mut out);
            flush_quote(&mut quote, &mut out);
            close_list(&mut list, &mut out);
            index += 1;
            let mut code = String::new();
            while index < lines.len() {
                if is_closing_fence(lines[index], fence_char, fence_len) {
                    index += 1;
                    break;
                }
                code.push_str(lines[index]);
                code.push('\n');
                index += 1;
            }
            out.push_str("<pre><code>");
            out.push_str(&escape_html(&code));
            out.push_str("</code></pre>\n");
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            flush_paragraph(&mut paragraph, &mut out);
            flush_quote(&mut quote, &mut out);
            close_list(&mut list, &mut out);
            index += 1;
            continue;
        }
        if let Some((level, content)) = parse_heading(line) {
            flush_paragraph(&mut paragraph, &mut out);
            flush_quote(&mut quote, &mut out);
            close_list(&mut list, &mut out);
            let _ = writeln!(out, "<h{level}>{}</h{level}>", render_inline(content));
            index += 1;
            continue;
        }
        if is_horizontal_rule(trimmed) {
            flush_paragraph(&mut paragraph, &mut out);
            flush_quote(&mut quote, &mut out);
            close_list(&mut list, &mut out);
            out.push_str("<hr>\n");
            index += 1;
            continue;
        }
        if let Some(rest) = strip_blockquote(line) {
            flush_paragraph(&mut paragraph, &mut out);
            close_list(&mut list, &mut out);
            quote.push(rest);
            index += 1;
            continue;
        }
        if let Some((kind, content)) = parse_list_item(line) {
            flush_paragraph(&mut paragraph, &mut out);
            flush_quote(&mut quote, &mut out);
            if list != Some(kind) {
                close_list(&mut list, &mut out);
                out.push_str(if kind == "ul" { "<ul>\n" } else { "<ol>\n" });
                list = Some(kind);
            }
            out.push_str("<li>");
            out.push_str(&render_inline(&content));
            out.push_str("</li>\n");
            index += 1;
            continue;
        }
        close_list(&mut list, &mut out);
        flush_quote(&mut quote, &mut out);
        paragraph.push(line);
        index += 1;
    }
    flush_paragraph(&mut paragraph, &mut out);
    flush_quote(&mut quote, &mut out);
    close_list(&mut list, &mut out);
    out
}

fn flush_paragraph(paragraph: &mut Vec<&str>, out: &mut String) {
    if paragraph.is_empty() {
        return;
    }
    let joined = paragraph.join("\n");
    paragraph.clear();
    out.push_str("<p>");
    out.push_str(&render_inline(&joined));
    out.push_str("</p>\n");
}

fn flush_quote(quote: &mut Vec<&str>, out: &mut String) {
    if quote.is_empty() {
        return;
    }
    let joined = quote.join("\n");
    quote.clear();
    out.push_str("<blockquote><p>");
    out.push_str(&render_inline(&joined));
    out.push_str("</p></blockquote>\n");
}

fn close_list(list: &mut Option<&'static str>, out: &mut String) {
    if let Some(kind) = list.take() {
        out.push_str(if kind == "ul" { "</ul>\n" } else { "</ol>\n" });
    }
}

fn opening_fence(line: &str) -> Option<(char, usize)> {
    let trimmed = line.trim_start();
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|ch| *ch == first).count();
    if count < 3 {
        return None;
    }
    let info = &trimmed[count..];
    if first == '`' && info.contains('`') {
        return None;
    }
    Some((first, count))
}

fn is_closing_fence(line: &str, fence_char: char, fence_len: usize) -> bool {
    let trimmed = line.trim();
    let count = trimmed.chars().take_while(|ch| *ch == fence_char).count();
    count >= fence_len && trimmed[count..].trim().is_empty()
}

fn parse_heading(line: &str) -> Option<(usize, &str)> {
    let trimmed = line.trim_start();
    let level = trimmed.chars().take_while(|ch| *ch == '#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &trimmed[level..];
    if rest.is_empty() {
        return None;
    }
    if !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let content = rest.trim();
    // Strip an optional closing `###` sequence only when preceded by whitespace
    // (so a heading like `# C#` keeps its trailing hash).
    let without_closing = content.trim_end_matches('#');
    let content = if without_closing.len() < content.len() && without_closing.ends_with([' ', '\t'])
    {
        without_closing.trim_end()
    } else {
        content
    };
    Some((level, content))
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    let mut marker = None;
    let mut count = 0;
    for ch in trimmed.chars() {
        if ch.is_whitespace() {
            continue;
        }
        if !matches!(ch, '-' | '*' | '_') {
            return false;
        }
        match marker {
            None => marker = Some(ch),
            Some(existing) if existing != ch => return false,
            Some(_) => {}
        }
        count += 1;
    }
    count >= 3
}

fn strip_blockquote(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix('>')?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

fn parse_list_item(line: &str) -> Option<(&'static str, String)> {
    let trimmed = line.trim_start();
    for bullet in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(bullet) {
            return Some(("ul", task_item_content(rest)));
        }
    }
    let digits = trimmed.chars().take_while(|ch| ch.is_ascii_digit()).count();
    if digits > 0 {
        let rest = &trimmed[digits..];
        if let Some(rest) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(("ol", task_item_content(rest)));
        }
    }
    None
}

fn task_item_content(content: &str) -> String {
    if let Some(rest) = content.strip_prefix("[ ] ") {
        return format!("☐ {rest}");
    }
    if let Some(rest) = content
        .strip_prefix("[x] ")
        .or_else(|| content.strip_prefix("[X] "))
    {
        return format!("☑ {rest}");
    }
    content.to_string()
}

fn render_inline(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    render_inline_chars(&chars, true)
}

fn render_inline_chars(chars: &[char], allow_links: bool) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '`' {
            let mut run = 1;
            while i + run < chars.len() && chars[i + run] == '`' {
                run += 1;
            }
            if let Some(close) = find_backtick_close(chars, i + run, run) {
                let inner: String = chars[i + run..close].iter().collect();
                out.push_str("<code>");
                out.push_str(&escape_html(inner.trim()));
                out.push_str("</code>");
                i = close + run;
            } else {
                for _ in 0..run {
                    out.push('`');
                }
                i += run;
            }
            continue;
        }
        if allow_links
            && ch == '!'
            && i + 1 < chars.len()
            && chars[i + 1] == '['
            && let Some((label, url, next)) = parse_inline_link(chars, i + 1)
        {
            // Images are never emitted as <img>: no remote or local resource
            // is fetched or embedded by the exported document.
            out.push_str("<span class=\"blocked-image\">[图片：");
            out.push_str(&escape_html(&label));
            out.push(']');
            let url = strip_link_title(&url);
            if !url.trim().is_empty() {
                out.push_str(" <span class=\"image-source\">");
                out.push_str(&escape_html(url.trim()));
                out.push_str("</span>");
            }
            out.push_str("</span>");
            i = next;
            continue;
        }
        if allow_links
            && ch == '['
            && let Some((label, url, next)) = parse_inline_link(chars, i)
        {
            let label_chars: Vec<char> = label.chars().collect();
            let label_html = render_inline_chars(&label_chars, false);
            let url = strip_link_title(&url);
            match safe_href(&url) {
                Some(href) => {
                    out.push_str("<a href=\"");
                    out.push_str(&escape_html(&href));
                    out.push_str("\" rel=\"noopener noreferrer nofollow\">");
                    out.push_str(&label_html);
                    out.push_str("</a>");
                }
                None => {
                    out.push_str(&label_html);
                    out.push_str(" <span class=\"blocked-link\">[");
                    out.push_str(&escape_html(url.trim()));
                    out.push_str("]</span>");
                }
            }
            i = next;
            continue;
        }
        push_escaped_char(&mut out, ch);
        i += 1;
    }
    out
}

fn find_backtick_close(chars: &[char], start: usize, run: usize) -> Option<usize> {
    let mut j = start;
    while j < chars.len() {
        if chars[j] == '`' {
            let mut count = 1;
            while j + count < chars.len() && chars[j + count] == '`' {
                count += 1;
            }
            if count == run {
                return Some(j);
            }
            j += count;
        } else {
            j += 1;
        }
    }
    None
}

/// Parse `[label](url)` starting at the `[` at `open_index`. Returns the label,
/// raw URL and the index just after the closing `)`.
fn parse_inline_link(chars: &[char], open_index: usize) -> Option<(String, String, usize)> {
    if chars.get(open_index) != Some(&'[') {
        return None;
    }
    let mut depth = 0usize;
    let mut j = open_index;
    loop {
        if j >= chars.len() {
            return None;
        }
        match chars[j] {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            '\n' => {}
            _ => {}
        }
        j += 1;
    }
    if chars.get(j + 1) != Some(&'(') {
        return None;
    }
    let label: String = chars[open_index + 1..j].iter().collect();
    let mut k = j + 2;
    let mut parens = 1usize;
    let mut url = String::new();
    while k < chars.len() {
        let ch = chars[k];
        match ch {
            '(' => {
                parens += 1;
                url.push(ch);
            }
            ')' => {
                parens -= 1;
                if parens == 0 {
                    return Some((label, url, k + 1));
                }
                url.push(ch);
            }
            '\n' | '<' | '>' => return None,
            _ => url.push(ch),
        }
        k += 1;
    }
    None
}

fn strip_link_title(url: &str) -> String {
    let trimmed = url.trim();
    if let Some(space) = trimmed.find(char::is_whitespace) {
        let title = trimmed[space..].trim();
        if title.starts_with('"') || title.starts_with('\'') {
            return trimmed[..space].trim().to_string();
        }
    }
    trimmed.to_string()
}

/// Return a safe href or `None`. Allows http(s), mailto and relative URLs;
/// rejects every other scheme (`javascript:`, `data:`, `file:`, ...) including
/// obfuscation with embedded control characters or whitespace.
fn safe_href(raw: &str) -> Option<String> {
    let cleaned: String = raw.trim().chars().filter(|ch| !ch.is_control()).collect();
    if cleaned.is_empty() {
        return None;
    }
    let scheme_probe: String = cleaned
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    if scheme_probe.starts_with("http://")
        || scheme_probe.starts_with("https://")
        || scheme_probe.starts_with("mailto:")
    {
        return Some(cleaned);
    }
    if scheme_probe.starts_with("//") {
        return None;
    }
    // Any colon before the first path/query/fragment delimiter is a scheme.
    let delimiter = scheme_probe.find([':', '/', '?', '#']);
    match delimiter {
        Some(index) if scheme_probe.as_bytes()[index] == b':' => None,
        Some(_) => Some(cleaned),
        None => {
            // An accepted scheme with no `//` (mailto handled above) or a plain
            // relative path; reject a dangling "scheme:" style token already
            // covered by the delimiter check.
            Some(cleaned)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_raw_html_and_script_text() {
        let rendered = render_inline("<script>alert('x')</script> <img src=x onerror=alert(1)>");
        assert!(!rendered.contains("<script"), "{rendered}");
        assert!(!rendered.contains("<img"), "{rendered}");
        assert!(rendered.contains("&lt;script&gt;alert(&#x27;x&#x27;)&lt;/script&gt;"));
        assert!(rendered.contains("&lt;img src=x onerror=alert(1)&gt;"));
    }

    #[test]
    fn safe_href_rejects_dangerous_schemes() {
        assert!(safe_href("https://example.com/a?b=1#c").is_some());
        assert!(safe_href("http://example.com").is_some());
        assert!(safe_href("mailto:someone@example.invalid").is_some());
        assert!(safe_href("notes/other.md").is_some());
        assert!(safe_href("#section").is_some());
        for bad in [
            "javascript:alert(1)",
            "JAVASCRIPT:alert(1)",
            " javascript:alert(1)",
            "java\tscript:alert(1)",
            "java\nscript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
            "file:///etc/passwd",
            "//evil.example/x",
        ] {
            assert!(safe_href(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn links_and_images_are_rendered_safely() {
        let rendered = render_inline(
            "see [docs](https://example.com/x) and [bad](javascript:alert(1)) and ![remote](https://evil.example/pixel.png)",
        );
        assert!(
            rendered.contains(
                "<a href=\"https://example.com/x\" rel=\"noopener noreferrer nofollow\">docs</a>"
            ),
            "{rendered}"
        );
        assert!(!rendered.contains("href=\"javascript"), "{rendered}");
        assert!(!rendered.contains("<img"), "{rendered}");
        assert!(!rendered.contains("src=\"https"), "{rendered}");
        assert!(rendered.contains("blocked-image"), "{rendered}");
    }

    #[test]
    fn markdown_blocks_render() {
        let md = "# Title\n\nHello **world** and `code & <tag>`.\n\n- one\n- two\n\n1. first\n2. second\n\n> quoted [link](https://example.com)\n\n```rust\nfn main() { println!(\"<hi>\"); }\n```\n";
        let html = render_markdown(md);
        assert!(html.contains("<h1>Title</h1>"), "{html}");
        assert!(
            html.contains("<p>Hello **world** and <code>code &amp; &lt;tag&gt;</code>.</p>"),
            "{html}"
        );
        assert!(
            html.contains("<ul>\n<li>one</li>\n<li>two</li>\n</ul>"),
            "{html}"
        );
        assert!(
            html.contains("<ol>\n<li>first</li>\n<li>second</li>\n</ol>"),
            "{html}"
        );
        assert!(
            html.contains("<blockquote><p>quoted <a href=\"https://example.com\""),
            "{html}"
        );
        assert!(
            html.contains(
                "<pre><code>fn main() { println!(&quot;&lt;hi&gt;&quot;); }\n</code></pre>"
            ),
            "{html}"
        );
    }

    #[test]
    fn raw_html_blocks_are_escaped_not_interpreted() {
        let md = "<script>\nalert('x')\n</script>\n\n<img src=\"https://evil.example/pixel.png\" onerror=\"alert(2)\">\n";
        let html = render_markdown(md);
        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("<img"), "{html}");
        assert!(html.contains("&lt;script&gt;"), "{html}");
        assert!(html.contains("onerror=&quot;alert(2)&quot;"), "{html}");
    }

    #[test]
    fn unclosed_code_fence_still_escapes_the_rest() {
        let html = render_markdown("```\n<script>alert(1)</script>\n");
        assert!(
            html.contains("<pre><code>&lt;script&gt;alert(1)&lt;/script&gt;\n</code></pre>"),
            "{html}"
        );
        assert!(!html.contains("<script"), "{html}");
    }
}
