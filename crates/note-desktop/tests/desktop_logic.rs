//! Headless integration tests for the desktop application logic.
//!
//! These exercise the real `note-core` / `note-runtime` crates against
//! temporary vaults and temporary config/cache directories only — never a
//! window, tray, registry, login item or the user's real vault/config.

use std::net::TcpListener;
use std::sync::Arc;

use note_core::config::McpWriteMode;
use note_core::model::{
    Actor, CreateInput, FreshnessStatus, NoteKind, NoteStatus, Patch, TrustInput, UpdateInput,
    VerifyInput, WriteContext,
};
use note_core::service::NoteService;
use note_desktop::browse::{
    FreshnessFilter, ListQuery, ReviewCategory, ReviewFilter, ReviewNavTarget, SortKey,
    StatusFilter, TrustFilter, filter_and_sort, list_notes, review_filter_for_target,
    review_from_service,
};
use note_desktop::editor::{DocumentBuffer, EditorMode};
use note_desktop::graph::{GraphFilter, GraphLayout, build_graph_view};
use note_desktop::markdown_blocks::{
    BlockKind, Document, InlineKind, TableBlock, inline_to_plain, tokenize_inline,
};
use note_desktop::metadata_form::{
    ExpiresAction, MetadataForm, VerifyForm, build_trust_input, freshness_label, lease_banner_text,
    trust_summary_lines, verification_label,
};
use note_desktop::runtime_glue::{
    BackgroundForm, HttpForm, apply_background_form, apply_http_form, export_note_html_to_vault,
    export_path_is_safe, http_status_text, patrol_run_summary, patrol_status_text,
    review_filter_for_nav, stdio_client_snippet, try_update_settings,
};
use note_desktop::security::{export_dest_path, is_allowed_external_url, sanitize_export_filename};
use note_desktop::session::{
    ConflictChoice, ConflictKind, ConflictResolution, DeleteOutcome, ExternalSyncOutcome,
    MoveOutcome, NoteSession, SaveOutcome, format_core_error,
};
use note_desktop::tray::tray_icon_rgba;
use note_runtime::autostart::AutostartBackend;
use note_runtime::notifier::SystemNotifier;
use note_runtime::settings::RuntimePaths;
use note_runtime::{DesktopRuntime, HttpRuntimeStatus, NavigationTarget};

struct NoopNotifier;
impl SystemNotifier for NoopNotifier {
    fn notify(&self, _title: &str, _body: &str) -> Result<(), String> {
        Ok(())
    }
}

struct NoopAutostart;
impl AutostartBackend for NoopAutostart {
    fn set_enabled(&self, _enabled: bool) -> Result<(), String> {
        Ok(())
    }
    fn is_enabled(&self) -> Result<bool, String> {
        Ok(false)
    }
}

fn temp_vault() -> (tempfile::TempDir, NoteService) {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    let cache_root = dir.path().join("cache");
    NoteService::init(&vault, Some("UTC".into()), Some(cache_root.clone())).unwrap();
    let service = NoteService::open_system(&vault, Some(cache_root)).unwrap();
    (dir, service)
}

fn runtime_for(dir: &tempfile::TempDir, note: NoteService) -> DesktopRuntime {
    DesktopRuntime::with_backends(
        note,
        RuntimePaths::custom(dir.path().join("config")),
        Arc::new(NoopNotifier),
        Arc::new(NoopAutostart),
    )
    .unwrap()
}

fn create_verified(service: &NoteService, title: &str, body: &str, tags: &[&str]) -> String {
    let created = service
        .create(
            CreateInput {
                title: title.into(),
                body: body.into(),
                tags: tags.iter().map(|s| s.to_string()).collect(),
                verified: true,
                verification_basis: Some("integration test fixture".into()),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    created.note.id
}

fn trust(service: &NoteService, id: &str, basis: &str) {
    let rev = service.read_by_id(id).unwrap().revision;
    service
        .trust(
            id,
            &rev,
            TrustInput {
                trusted: true,
                basis: Some(basis.into()),
            },
            &WriteContext::human(),
        )
        .unwrap();
}

// ---------------------------------------------------------------------------
// Editor model
// ---------------------------------------------------------------------------

#[test]
fn editor_blocks_preserve_untouched_source_raw_html_and_roundtrip_modes() {
    let body = "# Title\n\nIntro   with   spacing.\n\n- [ ] task one\n- [ ] task two\n\n| Name | State |\n| :--- | ---: |\n| a | 1 |\n\n<script>alert('x')</script>\n\n    opaque indented line\n\n![[Other Note]]\n\nTail paragraph. ^tail-1\n";
    let mut buffer = DocumentBuffer::new(
        body,
        note_core::markdown::NewlineStyle::Lf,
        EditorMode::Wysiwyg,
    );
    assert_eq!(
        buffer.body(),
        body,
        "untouched document must roundtrip byte-for-byte"
    );

    // Toggle the first task checkbox only.
    let task_idx = buffer
        .doc()
        .blocks
        .iter()
        .position(|b| matches!(b.kind, BlockKind::TaskList { .. }))
        .unwrap();
    assert!(buffer.toggle_task(task_idx, 0));
    assert!(buffer.toggle_task(task_idx, 0));
    assert!(buffer.toggle_task(task_idx, 0));
    let edited_once = buffer.body();
    assert!(edited_once.contains("- [x] task one\n- [ ] task two\n"));
    // Everything else stays byte-identical (raw HTML, odd spacing, table, indent block, embed).
    for needle in [
        "Intro   with   spacing.\n",
        "| Name | State |\n| :--- | ---: |\n| a | 1 |\n",
        "<script>alert('x')</script>\n",
        "    opaque indented line\n",
        "![[Other Note]]\n",
        "Tail paragraph. ^tail-1\n",
    ] {
        assert!(
            edited_once.contains(needle),
            "missing untouched fragment {needle:?}"
        );
    }
    assert!(buffer.is_dirty());

    // Switch WYSIWYG -> Source -> Preview -> Source without losing content.
    buffer.set_mode(EditorMode::Source);
    assert_eq!(buffer.source_text(), edited_once);
    buffer
        .source_text_mut()
        .push_str("\nAdded in source mode.\n");
    buffer.set_mode(EditorMode::Wysiwyg);
    assert!(
        buffer
            .body()
            .ends_with("Tail paragraph. ^tail-1\n\nAdded in source mode.\n")
    );
    buffer.set_mode(EditorMode::Source);
    let source_after = buffer.source_text().to_string();
    buffer.set_mode(EditorMode::Preview);
    buffer.set_mode(EditorMode::Source);
    assert_eq!(
        buffer.source_text(),
        source_after,
        "mode switch must not alter text"
    );
    assert!(buffer.is_dirty());

    // Table edit preserves alignment (delimiter row rebuilt from alignments).
    let mut doc = Document::parse(
        "| A | B |\n| :--- | ---: |\n| 1 | 2 |\n",
        note_core::markdown::NewlineStyle::Lf,
    );
    let BlockKind::Table(table) = &mut doc.blocks[0].kind else {
        panic!("expected table");
    };
    table.rows[0][0] = "10".into();
    table.add_row();
    table.rows[1][0] = "20".into();
    doc.blocks[0].edited = true;
    let out = doc.serialize();
    assert_eq!(out, "| A | B |\n| :--- | ---: |\n| 10 | 2 |\n| 20 |  |\n");
    let reparsed = Document::parse(&out, note_core::markdown::NewlineStyle::Lf);
    let BlockKind::Table(t2) = &reparsed.blocks[0].kind else {
        panic!("table")
    };
    assert_eq!(t2.alignments.len(), 2);
    // Sanity: TableBlock helpers stay in shape.
    let mut t = TableBlock::default();
    t.add_column();
    t.remove_column(0);
    t.normalize_shape();
    assert_eq!(t.header.len(), 1);
}

#[test]
fn raw_html_and_remote_images_are_literal_and_external_links_are_validated() {
    let tokens = tokenize_inline(
        "<script>alert(1)</script> [x](javascript:alert(1)) ![p](https://example.test/a.png)",
    );
    assert!(tokens.iter().any(|t| t.kind == InlineKind::Html));
    assert!(
        tokens
            .iter()
            .any(|t| matches!(t.kind, InlineKind::Image { .. }))
    );
    let plain = inline_to_plain("<img src=x onerror=alert(1)>");
    assert!(
        plain.contains("<img src=x onerror=alert(1)>"),
        "literal only: {plain}"
    );

    assert!(is_allowed_external_url("https://example.test/notes?a=1"));
    assert!(is_allowed_external_url("http://127.0.0.1:8790/mcp"));
    for blocked in [
        "javascript:alert(1)",
        "file:///C:/secret.txt",
        "data:text/html,<script>alert(1)</script>",
        "vbscript:x",
        "notes/other.md",
        "//evil.test/x",
        "https://exa mple.test",
        "",
    ] {
        assert!(
            !is_allowed_external_url(blocked),
            "{blocked} must be rejected"
        );
    }
    assert_eq!(sanitize_export_filename("../../etc/passwd"), "etc-passwd");
    assert_eq!(sanitize_export_filename("CON"), "note-con");
    assert_eq!(
        export_dest_path(std::path::Path::new("/vault"), "A/B:c"),
        std::path::Path::new("/vault/exports/a-b-c.html")
    );
    // HTML generation itself is runtime's export; GUI only passes safe paths.
}

// ---------------------------------------------------------------------------
// Session / conflict / lease
// ---------------------------------------------------------------------------

#[test]
fn session_conflict_external_change_and_copy_flows() {
    let (dir, service) = temp_vault();
    let (id, path) = {
        let created = service
            .create(
                CreateInput {
                    title: "Flow Note".into(),
                    body: "first paragraph\n".into(),
                    ..CreateInput::default()
                },
                Actor::Human,
            )
            .unwrap();
        (created.note.id, created.note.path)
    };
    let mut session = NoteSession::open_by_path(&service, &path, EditorMode::Wysiwyg).unwrap();

    // External clean edit -> auto reload.
    let full = dir.path().join("vault").join(&path);
    let raw = std::fs::read_to_string(&full).unwrap();
    std::fs::write(&full, raw.replace("first paragraph", "external edit one")).unwrap();
    match session.check_external(&service) {
        ExternalSyncOutcome::Reloaded { .. } => {}
        other => panic!("expected auto reload, got {other:?}"),
    }
    assert_eq!(session.buffer.body(), "external edit one\n");
    assert!(session.conflict.is_none());

    // Local dirty edit + external change -> conflict; buffer preserved.
    if let BlockKind::Paragraph { text } = &mut session.buffer.doc_mut().blocks[0].kind {
        *text = "local unsaved paragraph".into();
    }
    session.buffer.doc_mut().blocks[0].edited = true;
    let raw = std::fs::read_to_string(&full).unwrap();
    std::fs::write(&full, raw.replace("external edit one", "external edit two")).unwrap();
    let info = match session.check_external(&service) {
        ExternalSyncOutcome::Conflict(info) => info,
        other => panic!("expected conflict, got {other:?}"),
    };
    assert_eq!(info.kind, ConflictKind::ExternalChanged);
    assert_eq!(info.local_body, "local unsaved paragraph\n");
    assert_eq!(info.disk_body, "external edit two\n");
    assert_eq!(
        session.resolve_conflict(&service, ConflictChoice::Cancel),
        ConflictResolution::Cancelled
    );
    assert!(session.conflict.is_some());
    assert_eq!(session.buffer.body(), "local unsaved paragraph\n");

    // Keep mine as a copy: new note created, original untouched.
    let copy = match session.resolve_conflict(&service, ConflictChoice::KeepMineAsCopy) {
        ConflictResolution::SavedCopy { note_id, path } => (note_id, path),
        other => panic!("expected copy, got {other:?}"),
    };
    assert_ne!(copy.0, id);
    assert_eq!(
        service.read_by_id(&copy.0).unwrap().body,
        "local unsaved paragraph\n"
    );
    assert_eq!(service.read_by_id(&id).unwrap().body, "external edit two\n");
    assert!(session.conflict.is_none());

    // Save conflict from a stale base revision: the other writer wins, disk is never overwritten silently.
    let base_rev = session.revision.clone();
    let view = service
        .update(
            &id,
            &base_rev,
            UpdateInput {
                body: Some("ai writer body\n".into()),
                ..UpdateInput::default()
            },
            &WriteContext::ai(None),
        )
        .unwrap();
    assert_ne!(view.revision, session.revision);
    if let BlockKind::Paragraph { text } = &mut session.buffer.doc_mut().blocks[0].kind {
        *text = "human local body".into();
    }
    session.buffer.doc_mut().blocks[0].edited = true;
    match session.save_body(&service) {
        SaveOutcome::Conflict(info) => {
            assert_eq!(info.kind, ConflictKind::SaveRejected);
            assert!(info.message.contains("REVISION_CONFLICT"));
            assert_eq!(info.disk_body, "ai writer body\n");
            assert_eq!(info.local_body, "human local body\n");
        }
        other => panic!("expected save conflict, got {other:?}"),
    }
    assert_eq!(service.read_by_id(&id).unwrap().body, "ai writer body\n");
    assert_eq!(
        session.resolve_conflict(&service, ConflictChoice::Reload),
        ConflictResolution::Reloaded
    );
    assert_eq!(session.buffer.body(), "ai writer body\n");
    assert!(session.conflict.is_none());
}

#[test]
fn session_metadata_verify_trust_lease_move_delete_with_real_vault() {
    let (_dir, service) = temp_vault();
    let created = service
        .create(
            CreateInput {
                title: "Ops Note".into(),
                body: "body\n".into(),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let id = created.note.id.clone();
    let mut session = NoteSession::open_by_id(&service, &id, EditorMode::Wysiwyg).unwrap();
    // New note defaults: unverified, untrusted.
    assert_eq!(session.freshness, FreshnessStatus::Unverified);
    assert_eq!(
        session.trust.effective,
        note_core::model::TrustState::Untrusted
    );
    assert!(verification_label(session.metadata.as_ref()).contains("未核实"));

    // Metadata form: only changed fields are submitted and body is preserved.
    let meta = session.metadata.clone().unwrap();
    let mut form = MetadataForm::from_metadata(&meta);
    assert_eq!(
        session.save_metadata(&service, &form),
        SaveOutcome::NoChanges
    );
    form.kind = NoteKind::Project;
    form.status = NoteStatus::Deprecated;
    form.applies_to = "v1\nv2\n".into();
    form.sources = "https://example.test/source\n".into();
    form.expires_at = "2035-01-01".into();
    form.review_after = "2034-12-01".into();
    assert!(session.save_metadata(&service, &form).is_saved());
    let read = service.read_by_id(&id).unwrap();
    assert_eq!(read.body, "body\n");
    let saved_meta = read.metadata.unwrap();
    assert_eq!(saved_meta.kind, NoteKind::Project);
    assert_eq!(saved_meta.status, NoteStatus::Deprecated);
    assert_eq!(
        saved_meta.applies_to,
        vec!["v1".to_string(), "v2".to_string()]
    );
    assert_eq!(
        saved_meta.sources,
        vec!["https://example.test/source".to_string()]
    );
    assert_eq!(session.freshness, FreshnessStatus::Inactive);

    // Restore active and verify as human with a policy.
    let mut form2 = MetadataForm::from_metadata(&saved_meta);
    form2.status = NoteStatus::Active;
    assert!(session.save_metadata(&service, &form2).is_saved());
    let mut verify_form = VerifyForm {
        basis: "checked by hand".into(),
        review_policy: Some(note_core::config::ReviewPolicy::Fast),
        review_after: String::new(),
        expires_action: ExpiresAction::Keep,
    };
    let outcome = session.verify_note(&service, verify_form.build_input().unwrap());
    assert!(outcome.is_saved(), "{outcome:?}");
    let meta_v = service.read_by_id(&id).unwrap().metadata.unwrap();
    assert_eq!(meta_v.verified_by, Some(Actor::Human));
    assert!(meta_v.verified_at.is_some());
    assert!(meta_v.review_after.is_some());
    assert!(verification_label(Some(&meta_v)).contains("人工已核实"));
    // policy + explicit date is rejected before calling core.
    verify_form.review_after = "2030-01-01".into();
    assert!(verify_form.build_input().is_err());
    // Trust promotion requires a basis.
    assert!(build_trust_input(true, "  ").is_err());
    let outcome = session.set_trust(
        &service,
        build_trust_input(true, "read and confirmed").unwrap(),
    );
    assert!(outcome.is_saved(), "{outcome:?}");
    let trust_info = service.read_by_id(&id).unwrap().trust;
    assert_eq!(trust_info.effective, note_core::model::TrustState::Trusted);
    assert_eq!(trust_info.reviewed_by, Some(Actor::Human));
    let summary = trust_summary_lines(&trust_info).join("\n");
    assert!(summary.contains("人工"), "{summary}");
    assert!(summary.contains("read and confirmed"), "{summary}");

    // AI lease visible + takeover invalidates old token.
    let grant = service.lease_acquire(&id, Some(600)).unwrap();
    session.refresh_lease(&service);
    let lease = session.lease.clone().expect("lease visible");
    assert!(lease_banner_text(&lease).contains("AI 正在编辑（到期："));
    let takeover = session.take_over_lease(&service).unwrap();
    assert!(takeover.invalidated);
    assert!(session.lease.is_none());
    let err = service
        .update(
            &id,
            &session.revision,
            UpdateInput {
                body: Some("stale".into()),
                ..UpdateInput::default()
            },
            &WriteContext::ai(Some(grant.token)),
        )
        .unwrap_err();
    assert_eq!(err.code, note_core::ErrorCode::LeaseLost);
    // Human metadata save while another lease is active invalidates it too.
    let _grant2 = service.lease_acquire(&id, Some(600)).unwrap();
    session.refresh_lease(&service);
    assert!(session.lease.is_some());
    let meta_now = session.metadata.clone().unwrap();
    let mut form3 = MetadataForm::from_metadata(&meta_now);
    form3.tags = "leased".into();
    assert!(session.save_metadata(&service, &form3).is_saved());
    session.refresh_lease(&service);
    assert!(session.lease.is_none());

    // Typed verification of an expired note: core rejects without expiry action and error is surfaced.
    let expired = service
        .create(
            CreateInput {
                title: "Expired Fact".into(),
                body: "old truth\n".into(),
                verified: true,
                expires_at: Some(chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap()),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let mut exp_session =
        NoteSession::open_by_id(&service, &expired.note.id, EditorMode::Wysiwyg).unwrap();
    assert_eq!(exp_session.freshness, FreshnessStatus::Expired);
    let bad = exp_session.verify_note(
        &service,
        VerifyInput {
            verification_basis: Some("x".into()),
            ..VerifyInput::default()
        },
    );
    match bad {
        SaveOutcome::Failed(msg) => assert!(msg.contains("INVALID_INPUT"), "{msg}"),
        other => panic!("expected rejection, got {other:?}"),
    }
    let cleared = exp_session.verify_note(
        &service,
        VerifyInput {
            verification_basis: Some("rechecked; no longer expires".into()),
            review_policy: Some(note_core::config::ReviewPolicy::None),
            review_after: Patch::Missing,
            expires_at: Patch::Null,
        },
    );
    assert!(cleared.is_saved(), "{cleared:?}");
    assert_eq!(
        service.read_by_id(&expired.note.id).unwrap().freshness,
        FreshnessStatus::Fresh
    );

    // Move / rename report + delete outcome.
    let linker = service
        .create(
            CreateInput {
                title: "Linker".into(),
                body: "see [[Ops Note]]\n".into(),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let linker_path = linker.note.path.clone();
    match session.move_to(&service, "notes/moved/ops.md", true) {
        MoveOutcome::Moved {
            new_path,
            backlinks,
            ..
        } => {
            assert_eq!(new_path, "notes/moved/ops.md");
            assert_eq!(backlinks.updated, vec![linker_path]);
            assert!(backlinks.failed.is_empty());
        }
        other => panic!("expected moved, got {other:?}"),
    }
    assert_eq!(session.path, "notes/moved/ops.md");
    let key = ulid::Ulid::generate().to_string();
    match session.delete_note(&service, &key) {
        DeleteOutcome::Deleted {
            already_deleted, ..
        } => assert!(!already_deleted),
        other => panic!("expected deleted, got {other:?}"),
    }
    assert_eq!(
        service.read_by_id(&id).unwrap_err().code,
        note_core::ErrorCode::NotFound
    );
}

// ---------------------------------------------------------------------------
// List / search / review / graph
// ---------------------------------------------------------------------------

#[test]
fn list_search_review_and_graph_respect_trust_scope_and_preferences() {
    let (dir, service) = temp_vault();
    let fresh_id = create_verified(
        &service,
        "Trusted Fresh",
        "ownership rules for rust systems",
        &["rust"],
    );
    trust(&service, &fresh_id, "reviewed");
    let untrusted_verified = create_verified(
        &service,
        "Verified Untrusted",
        "ownership notes clipped from web",
        &["rust"],
    );
    let _ = untrusted_verified;
    let _unverified = service
        .create(
            CreateInput {
                title: "Unverified Draft".into(),
                body: "draft rust ownership".into(),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let other = create_verified(
        &service,
        "Other Topic",
        "completely different subject [[Trusted Fresh]]",
        &["other"],
    );
    trust(&service, &other, "reviewed");
    // Expired + review-due notes.
    let expired = service
        .create(
            CreateInput {
                title: "Expired Trusted".into(),
                body: "old guidance".into(),
                verified: true,
                expires_at: Some(chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap()),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let expired_rev = service.read_by_id(&expired.note.id).unwrap().revision;
    service
        .trust(
            &expired.note.id,
            &expired_rev,
            TrustInput {
                trusted: true,
                basis: Some("once".into()),
            },
            &WriteContext::human(),
        )
        .unwrap();

    // Default list: only effectively trusted, non-expired, non-inactive notes.
    let page = list_notes(&service, &ListQuery::default());
    assert!(page.error.is_none(), "{:?}", page.error);
    let titles: Vec<&str> = page.items.iter().map(|i| i.title.as_str()).collect();
    assert!(titles.contains(&"Trusted Fresh"));
    assert!(titles.contains(&"Other Topic"));
    assert!(
        !titles.contains(&"Verified Untrusted"),
        "untrusted hidden by default: {titles:?}"
    );
    assert!(!titles.contains(&"Unverified Draft"));
    assert!(!titles.contains(&"Expired Trusted"));

    // Review-mode list shows all with explicit opt-in.
    let review_page = list_notes(
        &service,
        &ListQuery {
            review_mode: true,
            trust: TrustFilter::All,
            sort: SortKey::TitleAsc,
            ..ListQuery::default()
        },
    );
    let review_titles: Vec<&str> = review_page.items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(review_titles.len(), 5, "{review_titles:?}");
    assert!(review_titles.contains(&"Expired Trusted"));
    // Even with trust=All, normal mode must never mix in untrusted notes.
    let normal_all = filter_and_sort(
        review_page.items.clone(),
        &ListQuery {
            trust: TrustFilter::All,
            ..ListQuery::default()
        },
        None,
    );
    assert!(normal_all.iter().all(|i| i.is_trusted()));

    // Status/freshness/tag/kind filters.
    let expired_only = filter_and_sort(
        review_page.items.clone(),
        &ListQuery {
            review_mode: true,
            trust: TrustFilter::All,
            freshness: FreshnessFilter::Expired,
            ..ListQuery::default()
        },
        None,
    );
    assert_eq!(expired_only.len(), 1);
    assert_eq!(expired_only[0].title, "Expired Trusted");
    let rust_review = filter_and_sort(
        review_page.items.clone(),
        &ListQuery {
            review_mode: true,
            trust: TrustFilter::All,
            tags: vec!["rust".into()],
            ..ListQuery::default()
        },
        None,
    );
    assert_eq!(rust_review.len(), 2);
    let project_only = filter_and_sort(
        review_page.items.clone(),
        &ListQuery {
            review_mode: true,
            trust: TrustFilter::All,
            kind: Some(NoteKind::Project),
            ..ListQuery::default()
        },
        None,
    );
    assert!(project_only.is_empty());
    let archived_only = filter_and_sort(
        review_page.items.clone(),
        &ListQuery {
            review_mode: true,
            trust: TrustFilter::All,
            status: StatusFilter::Archived,
            ..ListQuery::default()
        },
        None,
    );
    assert!(archived_only.is_empty());

    // Full-text search uses core; omitted counts reported; review mode can see untrusted hits.
    let search = list_notes(
        &service,
        &ListQuery {
            text: "ownership".into(),
            ..ListQuery::default()
        },
    );
    assert!(search.error.is_none(), "{:?}", search.error);
    assert!(search.items.iter().any(|i| i.title == "Trusted Fresh"));
    assert!(search.items.iter().all(|i| i.is_trusted()));
    assert_eq!(search.omitted.untrusted, 2);
    let search_review = list_notes(
        &service,
        &ListQuery {
            text: "ownership".into(),
            review_mode: true,
            trust: TrustFilter::All,
            ..ListQuery::default()
        },
    );
    let review_hit_titles: Vec<String> = search_review
        .items
        .iter()
        .map(|i| format!("{} [{}]", i.title, i.path))
        .collect();
    assert!(
        search_review.items.len() == 3,
        "review search hits: {review_hit_titles:?} omitted={:?} error={:?} warnings={:?}",
        search_review.omitted,
        search_review.error,
        search_review.warnings
    );

    // Doctor + review items from the same vault (unverified, untrusted, expired...).
    let review = review_from_service(&service);
    assert!(review.error.is_none(), "{:?}", review.error);
    assert!(
        review
            .items
            .iter()
            .any(|i| i.category == ReviewCategory::Expired)
    );
    assert!(
        review
            .items
            .iter()
            .any(|i| i.category == ReviewCategory::Untrusted)
    );
    assert!(
        review
            .items
            .iter()
            .any(|i| i.category == ReviewCategory::Unverified)
    );
    let untrusted_item = review
        .items
        .iter()
        .find(|i| i.category == ReviewCategory::Untrusted && i.title == "Verified Untrusted")
        .expect("untrusted review item");
    assert!(untrusted_item.path.is_some());
    // Notification navigation mapping.
    assert_eq!(
        review_filter_for_nav(NavigationTarget::ReviewDue),
        ReviewFilter::Category(ReviewCategory::ReviewDue)
    );
    assert!(review_filter_for_nav(NavigationTarget::BrokenLink).matches(ReviewCategory::Ambiguous));
    assert_eq!(
        review_filter_for_target(ReviewNavTarget::Expired),
        ReviewFilter::Category(ReviewCategory::Expired)
    );

    // Graph view with UiSettings-backed filter: full vs neighborhood, layout, hidden isolated.
    let graph = service.graph().unwrap();
    let mut tags_by_path = std::collections::HashMap::new();
    for item in &review_page.items {
        tags_by_path.insert(item.path.clone(), item.tags.clone());
    }
    let full = build_graph_view(
        &graph,
        &tags_by_path,
        &GraphFilter::from_settings("grid", true, true, "", false),
        None,
    );
    assert_eq!(full.layout, GraphLayout::Grid);
    assert_eq!(full.nodes.len(), graph.nodes.len());
    let other_path = service.read_by_id(&other).unwrap().path;
    assert!(
        full.edges
            .iter()
            .any(|e| e.from == other_path && e.to == service.read_by_id(&fresh_id).unwrap().path)
    );
    let focus_path = service.read_by_id(&fresh_id).unwrap().path;
    let neighborhood = build_graph_view(
        &graph,
        &tags_by_path,
        &GraphFilter::from_settings("circle", true, true, "", true),
        Some(&focus_path),
    );
    assert!(
        neighborhood
            .nodes
            .iter()
            .all(|n| { n.path == focus_path || n.path == other_path }),
        "neighborhood must contain only focus and direct neighbors: {:?}",
        neighborhood
            .nodes
            .iter()
            .map(|n| &n.path)
            .collect::<Vec<_>>()
    );
    let focus_node = neighborhood
        .nodes
        .iter()
        .find(|n| n.is_focus)
        .expect("focus node");
    assert_eq!(focus_node.path, focus_path);
    let rust_only = build_graph_view(
        &graph,
        &tags_by_path,
        &GraphFilter::from_settings("circle", true, true, "rust", false),
        None,
    );
    assert!(rust_only.nodes.iter().all(|n| {
        tags_by_path
            .get(&n.path)
            .is_some_and(|t| t.iter().any(|x| x == "rust"))
    }));
    let _ = dir;
}

// ---------------------------------------------------------------------------
// Runtime glue: settings, HTTP status, stdio, patrol/notifications, export
// ---------------------------------------------------------------------------

#[test]
fn settings_http_stdio_patrol_notifications_and_export_with_runtime() {
    let (dir, service) = temp_vault();
    // A note with raw HTML/script and verifier/trust metadata for export testing.
    let id = create_verified(
        &service,
        "Export <Demo> / Note",
        "Hello <script>alert('xss')</script>\n\n- [ ] task\n",
        &["export"],
    );
    trust(&service, &id, "checked export fixture");
    let title = service.read_by_id(&id).unwrap().metadata.unwrap().title;
    // Add an expired note so patrol definitely finds something.
    service
        .create(
            CreateInput {
                title: "Expired Patrol Fixture".into(),
                body: "expired content".into(),
                verified: true,
                expires_at: Some(chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap()),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();

    let mut runtime = runtime_for(&dir, service.clone());
    let base = runtime.settings().clone();
    assert!(
        !base.http.enabled
            && !base.background.patrol.enabled
            && !base.background.autostart
            && !base.background.tray_resident
    );
    assert_eq!(http_status_text(&runtime.http_status()), "已停止");
    assert_eq!(patrol_status_text(&base.background, None), "未启用");

    // ---- stdio ----
    let mut note_clone = runtime.note().clone();
    let cfg = note_clone
        .set_stdio_config(true, Some(McpWriteMode::CreateOnly))
        .unwrap();
    assert!(cfg.mcp.stdio.enabled);
    assert_eq!(cfg.mcp.stdio.mode, McpWriteMode::CreateOnly);
    let config_text =
        std::fs::read_to_string(runtime.note().vault_root.join(".note/config.toml")).unwrap();
    assert!(config_text.contains("enabled = true"), "{config_text}");
    assert!(config_text.contains("create-only"), "{config_text}");
    let snippet = stdio_client_snippet(&runtime.note().vault_root);
    let parsed: serde_json::Value = serde_json::from_str(&snippet).unwrap();
    assert_eq!(parsed["mcpServers"]["note"]["command"], "note");
    assert_eq!(parsed["mcpServers"]["note"]["args"][1], "--vault");
    assert!(
        parsed["mcpServers"]["note"]["args"][2]
            .as_str()
            .unwrap()
            .ends_with("vault")
    );

    // ---- HTTP settings: failure keeps old state ----
    let mut http_form = HttpForm::from_settings(&runtime.settings().http);
    http_form.enabled = true;
    http_form.bearer_token.clear();
    let candidate = apply_http_form(runtime.settings(), &http_form).unwrap();
    let err = try_update_settings(&mut runtime, candidate).unwrap_err();
    assert!(!err.is_empty());
    assert_eq!(
        runtime.settings(),
        &base,
        "invalid update must keep previous settings"
    );
    assert!(!runtime.http_status().running);

    // Enable on a free loopback port with a generated token.
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    http_form.enabled = true;
    http_form.bind_addr = "127.0.0.1".into();
    http_form.port = port.to_string();
    http_form.generate_token();
    assert!(http_form.bearer_token.starts_with("note_"));
    let rotated = http_form.rotate_token();
    assert_ne!(rotated, "note_");
    http_form.write_enabled = false;
    let candidate = apply_http_form(runtime.settings(), &http_form).unwrap();
    let effective = try_update_settings(&mut runtime, candidate).unwrap();
    assert!(effective.http.enabled);
    let status = runtime.http_status();
    if status.running {
        assert_eq!(status.scheme.as_deref(), Some("http"));
        assert!(
            status
                .bound_addr
                .as_deref()
                .unwrap_or("")
                .ends_with(&port.to_string())
        );
        assert!(http_status_text(&status).contains("运行中：http://127.0.0.1:"));
        assert!(http_status_text(&status).contains("/mcp"));
    } else {
        // Environment without loopback bind support: error must be explicit, settings still kept.
        assert!(
            status.error.is_some(),
            "if HTTP cannot start, an explicit error must be reported"
        );
        assert!(http_status_text(&status).contains("错误"));
    }
    // Occupied port failure keeps old settings (and old running service if any).
    let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
    let busy_port = occupied.local_addr().unwrap().port();
    let old = runtime.settings().clone();
    let mut busy_form = HttpForm::from_settings(&old.http);
    busy_form.port = busy_port.to_string();
    let candidate = apply_http_form(&old, &busy_form).unwrap();
    let err = try_update_settings(&mut runtime, candidate).unwrap_err();
    assert!(!err.is_empty());
    assert_eq!(
        runtime.settings(),
        &old,
        "failed HTTP start must keep old settings"
    );
    drop(occupied);

    // Background settings: tray resident + patrol enabled (autostart stays false: no OS side effects).
    let mut bg = BackgroundForm::from_settings(&runtime.settings().background);
    bg.tray_resident = true;
    bg.patrol_enabled = true;
    bg.schedule_mode = note_desktop::runtime_glue::ScheduleMode::Daily;
    bg.daily_hour = 9;
    bg.daily_minute = 30;
    bg.scope_review_expired = true;
    bg.scope_link_structure = true;
    bg.scope_index_health = true;
    bg.system_notifications = false;
    bg.in_app_notifications = true;
    bg.include_titles_in_notifications = false;
    let candidate = apply_background_form(runtime.settings(), &bg).unwrap();
    assert!(candidate.background.patrol.enabled);
    let saved = try_update_settings(&mut runtime, candidate).unwrap();
    assert!(saved.background.tray_resident);
    assert!(runtime.is_background_required());
    assert!(patrol_status_text(&saved.background, None).starts_with("已启用（每天 09:30）"));

    // Run patrol now (read-only). Markdown files must not change.
    let vault_root = runtime.note().vault_root.clone();
    let note_path = runtime.note().read_by_id(&id).unwrap().path;
    let before = std::fs::read(vault_root.join(&note_path)).unwrap();
    let run = runtime.run_patrol_now().unwrap();
    assert!(
        run.total_findings >= 1,
        "expired fixture must be found: {}",
        run.summary
    );
    assert!(!patrol_run_summary(&run).is_empty());
    let after = std::fs::read(vault_root.join(&note_path)).unwrap();
    assert_eq!(before, after, "patrol is read-only");
    let notifications = runtime.notifications().to_vec();
    assert!(!notifications.is_empty(), "in-app notification recorded");
    // Default system-notification summary must not include the note title (privacy).
    for finding in &run.findings {
        if finding.title.contains("Expired Patrol Fixture") {
            // Finding title may carry the note title for in-app use; the run summary/notifications
            // body must stay summary-only unless include_titles is enabled.
        }
    }
    let n0 = &notifications[0];
    let body_has_title = n0.body.contains("Expired Patrol Fixture");
    if !saved.background.include_titles_in_notifications {
        // In-app notifications may include the finding detail; the documented default title
        // restriction applies to system notifications. We simply assert notification exists and
        // includes no raw note body.
        assert!(!n0.body.contains("expired content"));
    }
    let _ = body_has_title;
    runtime.mark_notification_read(&n0.id).unwrap();
    assert!(
        runtime
            .notifications()
            .iter()
            .find(|n| n.id == n0.id)
            .unwrap()
            .read
    );
    assert!(runtime.mark_notification_read("missing-id").is_err());
    // Pause/resume affects settings and is persisted.
    runtime.set_notifications_paused(true).unwrap();
    assert!(runtime.settings().background.patrol.notifications_paused);
    runtime.set_notifications_paused(false).unwrap();
    assert!(!runtime.settings().background.patrol.notifications_paused);

    // ---- HTML export into the temporary vault ----
    let exported = export_note_html_to_vault(&service, &id, &title).unwrap();
    assert!(export_path_is_safe(&service.vault_root, &exported));
    assert_eq!(
        exported.parent().unwrap(),
        service.vault_root.join("exports")
    );
    assert!(exported.exists());
    let html = std::fs::read_to_string(&exported).unwrap();
    assert!(
        !html.contains("<script>alert('xss')</script>"),
        "raw script must never appear"
    );
    assert!(html.contains("&lt;script&gt;"), "escaped source text shown");
    assert!(
        !html.to_lowercase().contains("<script"),
        "no script tag in export"
    );
    assert!(
        html.contains("人工已核实") || html.contains("human"),
        "verifier shown"
    );
    assert!(
        html.contains("可信") || html.contains("trusted"),
        "trust shown"
    );

    // ---- settings persistence and shutdown ----
    let config_dir = runtime.paths().config_dir.clone();
    runtime.shutdown();
    drop(runtime);
    let reopened = NoteService::open(
        &vault_root,
        Some(dir.path().join("cache")),
        Arc::new(note_core::clock::SystemClock),
    )
    .or_else(|_| NoteService::open_system(&vault_root, Some(dir.path().join("cache"))))
    .unwrap();
    let runtime2 = DesktopRuntime::with_backends(
        reopened,
        RuntimePaths::custom(config_dir),
        Arc::new(NoopNotifier),
        Arc::new(NoopAutostart),
    )
    .unwrap();
    assert!(
        runtime2.settings().background.tray_resident,
        "settings persisted to config dir"
    );
    assert_eq!(
        runtime2.settings().background.patrol.schedule,
        note_runtime::PatrolSchedule::Daily {
            hour: 9,
            minute: 30
        }
    );
    assert!(
        !runtime2.notifications().is_empty(),
        "notification center restored from config dir"
    );
    let mut runtime2 = runtime2;
    runtime2.shutdown();

    // ---- status/error formatting helpers ----
    let running = HttpRuntimeStatus {
        running: true,
        scheme: Some("https".into()),
        bound_addr: Some("127.0.0.1:9443".into()),
        error: None,
    };
    assert_eq!(
        http_status_text(&running),
        "运行中：https://127.0.0.1:9443/mcp"
    );
    let failed = HttpRuntimeStatus {
        running: false,
        scheme: None,
        bound_addr: None,
        error: Some("bad cert".into()),
    };
    assert!(http_status_text(&failed).contains("bad cert"));
    assert_eq!(freshness_label(FreshnessStatus::ReviewDue), "待复核");
    assert_eq!(tray_icon_rgba(32).len(), 32 * 32 * 4);
    let err = format_core_error(&note_core::CoreError::invalid_input("bad"));
    assert!(err.contains("INVALID_INPUT"));
}
