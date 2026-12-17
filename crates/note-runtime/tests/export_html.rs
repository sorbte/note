//! HTML export integration tests: exact destination path, self-contained safe
//! markup, no unescaped scripts/active HTML, no auto-loaded remote resources,
//! and presence of freshness/trust/verifier/source provenance.

mod common;

use std::fs;

use common::*;
use note_runtime::{export_note_html, export_note_html_path};

const MALICIOUS_BODY: &str = r#"# 标题一

正文段落，含 <script>alert('x')</script> 与 <img src="https://tracker.example/pixel.png" onerror="alert(1)"> 原文。

- 列表项 [安全链接](https://example.com/doc)
- 列表项 [危险链接](javascript:alert(1)) 和 ![远程图](https://cdn.example/x.png)

> 引用内容 `inline <code>`

```rust
fn main() { let x = "<script>"; }
```

<script>alert('block')</script>
"#;

#[test]
fn export_writes_self_contained_safe_html_with_provenance() {
    let env = TestEnv::new();
    let id = env.add_note_with("Export Safety Note", MALICIOUS_BODY, |input| {
        input.verified = true;
        input.verification_basis = Some("test verification basis".into());
        input.review_after = Some(chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        input.sources = vec![
            "https://example.com/source".to_string(),
            "javascript:alert('source')".to_string(),
        ];
    });
    let before = env.vault_snapshot();

    // `dest` is the exact target file; missing parent directories are created.
    let dest = env
        .dir
        .path()
        .join("export out")
        .join("nested")
        .join("safe.html");
    export_note_html(&env.note, &id, &dest).expect("export succeeds");
    assert!(dest.is_file(), "export file created at the exact dest path");
    assert_eq!(
        env.vault_snapshot(),
        before,
        "export outside the vault leaves it untouched"
    );

    let html = fs::read_to_string(&dest).unwrap();
    let lower = html.to_ascii_lowercase();
    assert!(html.starts_with("<!DOCTYPE html>"), "{html:.200}");
    assert!(
        lower.contains("content-security-policy"),
        "CSP meta present"
    );
    assert!(
        html.contains("default-src 'none'"),
        "CSP denies everything by default"
    );
    assert!(html.contains("img-src 'none'"), "CSP blocks images");
    assert!(
        !lower.contains("<script"),
        "no unescaped script tags: {html}"
    );
    assert!(
        !lower.contains("</script>"),
        "no unescaped closing script tags"
    );
    assert!(
        !lower.contains("<img"),
        "no img tags (remote images are not loaded)"
    );
    assert!(!lower.contains("<iframe"), "no iframe tags");
    assert!(
        !lower.contains("onerror=\"alert"),
        "event handlers are not live attributes"
    );
    assert!(
        !lower.contains("href=\"javascript:"),
        "javascript: links are not emitted"
    );
    assert!(
        !lower.contains("src=\"https://") && !lower.contains("src='https://"),
        "no remote resource src attributes"
    );

    // Raw HTML from Markdown is shown as escaped text.
    assert!(
        html.contains("&lt;script&gt;alert(&#x27;x&#x27;)&lt;/script&gt;"),
        "raw script markup escaped as visible text"
    );
    assert!(
        html.contains("&lt;img src=&quot;https://tracker.example/pixel.png&quot; onerror=&quot;alert(1)&quot;&gt;"),
        "raw img markup escaped as visible text"
    );
    assert!(html.contains("&lt;script&gt;alert(&#x27;block&#x27;)&lt;/script&gt;"));
    // Markdown image syntax becomes an inert placeholder, not an image request.
    assert!(html.contains("blocked-image"), "image placeholder rendered");
    assert!(html.contains("[图片：远程图]"), "image alt text shown");
    assert!(!html.contains("<img"));

    // Simple Markdown rendering.
    assert!(html.contains("<h1>标题一</h1>"), "heading rendered");
    assert!(
        html.contains(
            "<a href=\"https://example.com/doc\" rel=\"noopener noreferrer nofollow\">安全链接</a>"
        ),
        "safe link rendered"
    );
    assert!(
        html.contains("<ul>") && html.contains("<li>"),
        "list rendered"
    );
    assert!(html.contains("<blockquote><p>"), "quote rendered");
    assert!(
        html.contains("<pre><code>fn main()"),
        "fenced code rendered"
    );
    assert!(
        html.contains("&lt;script&gt;&quot;; }") || html.contains("&lt;script&gt;\"; }"),
        "code fence content escaped: {html}"
    );

    // Provenance: freshness, trust, verifier and sources are displayed.
    assert!(
        html.contains("<h1>Export Safety Note</h1>"),
        "note title displayed"
    );
    assert!(html.contains("时效状态"), "freshness row present");
    assert!(
        html.contains("有效（fresh）"),
        "derived freshness label present"
    );
    assert!(html.contains("信任评审"), "trust section present");
    assert!(
        html.contains("未信任（untrusted）"),
        "effective trust shown"
    );
    assert!(
        html.contains("人工（human）"),
        "verifier actor shown as human"
    );
    assert!(html.contains("核实者 verified_by"), "verifier row present");
    assert!(
        html.contains("test verification basis"),
        "verification basis shown"
    );
    assert!(html.contains("来源 sources"), "sources row present");
    assert!(
        html.contains("<a href=\"https://example.com/source\" rel=\"noopener noreferrer nofollow\">https://example.com/source</a>"),
        "http source rendered as link"
    );
    // A source with a dangerous scheme is displayed as plain text, not linked.
    assert!(html.contains("javascript:alert(&#x27;source&#x27;)"));
    assert!(!html.contains("href=\"javascript:"));
    assert!(html.contains("2026-12-01"), "review date displayed");
    assert!(html.contains(&id), "note id displayed");

    // export_note_html_path writes the same exact file and reports its path.
    let dest2 = env.dir.path().join("exports").join("again.html");
    let returned = export_note_html_path(&env.note, &id, &dest2).unwrap();
    assert_eq!(returned, dest2);
    assert_eq!(fs::read_to_string(&dest2).unwrap(), html);
}

#[test]
fn export_allows_writing_into_vault_exports_dir_and_creates_parent() {
    let env = TestEnv::new();
    let id = env.add_note("Vault Export", "# Hello\n\nBody with <b>raw</b> html.");
    let before = env.vault_snapshot();
    let dest = env.vault.join("exports").join("vault-export.html");
    export_note_html(&env.note, &id, &dest).expect("export into vault exports dir");
    assert!(dest.is_file());
    let after = env.vault_snapshot();
    assert_eq!(
        after.len(),
        before.len() + 1,
        "only the export file was added"
    );
    for (name, bytes) in &before {
        assert_eq!(
            after.get(name),
            Some(bytes),
            "existing vault file changed: {name}"
        );
    }
    let html = fs::read_to_string(&dest).unwrap();
    assert!(html.contains("&lt;b&gt;raw&lt;/b&gt;"), "raw HTML escaped");
    assert!(!html.contains("<b>raw</b>"));
}

#[test]
fn export_rejects_directories_and_unknown_ids() {
    let env = TestEnv::new();
    let id = env.add_note("Note", "Body");
    let dir_dest = env.dir.path().join("some-dir");
    fs::create_dir_all(&dir_dest).unwrap();
    let err = export_note_html(&env.note, &id, &dir_dest)
        .unwrap_err()
        .to_string();
    assert!(err.contains("目录"), "{err}");
    let missing = export_note_html(&env.note, "no-such-note-id", &env.dir.path().join("x.html"))
        .unwrap_err()
        .to_string();
    assert!(
        err.is_empty() || missing.contains("导出 HTML 失败"),
        "{missing}"
    );
    assert!(!env.dir.path().join("x.html").exists());
}

#[test]
fn export_escapes_title_and_metadata_text() {
    let env = TestEnv::new();
    let id = env.add_note_with("Plain Title <script>alert('t')</script>", "Body", |input| {
        input.summary = Some("Summary <img src=x onerror=alert(2)>".into());
        input.tags = vec!["<b>tag</b>".into()];
        input.verified = true;
        input.verification_basis = Some("<script>basis</script>".into());
    });
    let dest = env.dir.path().join("title.html");
    export_note_html(&env.note, &id, &dest).unwrap();
    let html = fs::read_to_string(&dest).unwrap();
    let lower = html.to_ascii_lowercase();
    assert!(!lower.contains("<script"), "title/body script not live");
    assert!(!lower.contains("<img"), "summary img not live");
    assert!(
        html.contains("&lt;script&gt;alert(&#x27;t&#x27;)&lt;/script&gt;"),
        "title escaped"
    );
    assert!(
        html.contains("&lt;img src=x onerror=alert(2)&gt;"),
        "summary escaped"
    );
    assert!(html.contains("&lt;b&gt;tag&lt;/b&gt;"), "tags escaped");
    assert!(
        html.contains("&lt;script&gt;basis&lt;/script&gt;"),
        "verification basis escaped"
    );
}
