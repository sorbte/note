//! Security helpers shared by the desktop UI.
//!
//! All Markdown is treated as untrusted display data: the app never executes
//! HTML/scripts, never auto-loads remote images, only opens `http(s)` URLs in
//! the system browser after an explicit click, and only exports to a sanitized
//! file name under `<vault>/exports/`.

use std::path::{Path, PathBuf};

/// Only explicit `http://` or `https://` URLs with a host are allowed to be
/// handed to the system browser. Everything else (`javascript:`, `file:`,
/// `data:`, `vbscript:`, relative paths, control characters) is rejected.
pub fn is_allowed_external_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 {
        return false;
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if let Some(rest) = lower.strip_prefix("https://") {
        rest
    } else if let Some(rest) = lower.strip_prefix("http://") {
        rest
    } else {
        return false;
    };
    // A host must be present and not start with a path/query/fragment delimiter.
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..host_end];
    if host.is_empty() || host.starts_with(':') || host.starts_with('.') {
        return false;
    }
    // Basic shape checks; the system browser performs the real request.
    host.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']'))
}

/// Returns true when the target looks like an external URL (has a scheme or
/// is protocol-relative). Used to decide between opening the system browser
/// and resolving an internal vault link via the link graph.
pub fn is_external_target(target: &str) -> bool {
    let t = target.trim();
    if t.starts_with("//") {
        return true;
    }
    match t.find(':') {
        Some(pos) if pos > 0 => {
            let scheme = &t[..pos];
            scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        }
        _ => false,
    }
}

/// Open an external link in the system browser after validating the scheme.
/// This is the only place the UI calls `webbrowser::open`.
pub fn open_external_url(url: &str) -> Result<(), String> {
    if !is_allowed_external_url(url) {
        return Err(
            "已拒绝打开非 http/https 链接（仅允许在系统浏览器中打开 http/https 地址）".to_string(),
        );
    }
    webbrowser::open(url.trim()).map_err(|err| format!("无法打开系统浏览器：{err}"))?;
    Ok(())
}

/// Turn a note title into a safe single path component for `<vault>/exports/`.
/// Only letters/digits (Unicode), `-` and `_` survive; everything else becomes
/// `-`. The result can never contain path separators, `..`, or Windows
/// reserved device names.
pub fn sanitize_export_filename(title: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in title.trim().chars() {
        if out.chars().count() >= 80 {
            break;
        }
        let keep = ch.is_alphanumeric() || ch == '_';
        if keep {
            let lower = ch.to_lowercase().next().unwrap_or(ch);
            out.push(lower);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let mut cleaned = out.trim_matches(['-', '.']).to_string();
    while cleaned.contains("--") {
        cleaned = cleaned.replace("--", "-");
    }
    if cleaned.is_empty() {
        cleaned = "note".to_string();
    }
    let upper = cleaned.to_ascii_uppercase();
    let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.len() == 4
            && upper.as_bytes()[3].is_ascii_digit());
    if reserved {
        cleaned = format!("note-{cleaned}");
    }
    cleaned
}

/// Deterministic export target: `<vault_root>/exports/<sanitized-title>.html`.
/// The title is sanitized, so the result is always a direct child of `exports`.
pub fn export_dest_path(vault_root: &Path, title: &str) -> PathBuf {
    vault_root
        .join("exports")
        .join(format!("{}.html", sanitize_export_filename(title)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_url_validation_only_allows_http_and_https() {
        assert!(is_allowed_external_url("https://example.test/docs?a=1#b"));
        assert!(is_allowed_external_url("http://127.0.0.1:8790/mcp"));
        assert!(is_allowed_external_url("HTTP://Example.Test"));
        assert!(!is_allowed_external_url("javascript:alert(1)"));
        assert!(!is_allowed_external_url("JavaScript:alert(1)"));
        assert!(!is_allowed_external_url("file:///C:/Windows/win.ini"));
        assert!(!is_allowed_external_url(
            "data:text/html,<script>alert(1)</script>"
        ));
        assert!(!is_allowed_external_url("vbscript:msgbox(1)"));
        assert!(!is_allowed_external_url("https://"));
        assert!(!is_allowed_external_url("https:///path"));
        assert!(!is_allowed_external_url("https://exa mple.test"));
        assert!(!is_allowed_external_url("https://example.test/\nX-Test: 1"));
        assert!(!is_allowed_external_url("notes/other.md"));
        assert!(!is_allowed_external_url("//example.test/x"));
        assert!(!is_allowed_external_url("mailto:someone@example.test"));
    }

    #[test]
    fn external_target_detection() {
        assert!(is_external_target("https://example.test/a"));
        assert!(is_external_target("mailto:a@b.test"));
        assert!(is_external_target("//example.test"));
        assert!(!is_external_target("notes/other.md"));
        assert!(!is_external_target("#heading"));
        assert!(!is_external_target("assets/pic.png"));
    }

    #[test]
    fn export_filename_is_sanitized_and_bounded() {
        assert_eq!(sanitize_export_filename("Hello World"), "hello-world");
        assert_eq!(sanitize_export_filename("../../etc/passwd"), "etc-passwd");
        assert_eq!(sanitize_export_filename("a\\b/c:d*e?f"), "a-b-c-d-e-f");
        assert_eq!(sanitize_export_filename(".."), "note");
        assert_eq!(sanitize_export_filename("   "), "note");
        assert_eq!(sanitize_export_filename("CON"), "note-con");
        assert_eq!(sanitize_export_filename("com1"), "note-com1");
        assert_eq!(
            sanitize_export_filename("我的笔记：时效与信任"),
            "我的笔记-时效与信任"
        );
        let long = "a".repeat(200);
        assert!(sanitize_export_filename(&long).chars().count() <= 80);
        let dest = export_dest_path(Path::new("/tmp/vault"), "../../evil title");
        assert_eq!(dest, Path::new("/tmp/vault/exports/evil-title.html"));
        assert!(dest.parent().unwrap().ends_with("exports"));
    }
}
