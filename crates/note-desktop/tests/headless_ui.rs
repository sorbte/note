//! Headless egui smoke tests: drive the real `NoteApp::render_ui` through
//! `egui::Context::run_ui` with no window, no tray, no registry and a temporary
//! vault/config dir. Catches panics and state bugs in the rendering code paths.

use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use note_core::model::{Actor, CreateInput, TrustInput, WriteContext};
use note_core::service::NoteService;
use note_desktop::app::{NoteApp, View};
use note_desktop::browse::ReviewFilter;
use note_desktop::editor::EditorMode;
use note_desktop::graph::GraphLayout;
use note_desktop::session::ConflictChoice;
use note_runtime::DesktopRuntime;
use note_runtime::autostart::AutostartBackend;
use note_runtime::notifier::SystemNotifier;
use note_runtime::settings::{PatrolScope, RuntimePaths};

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

fn frame_input() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 900.0),
        )),
        ..Default::default()
    }
}

#[test]
fn headless_render_all_views_modes_editors_and_conflicts() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    let cache = dir.path().join("cache");
    NoteService::init(&vault, Some("UTC".into()), Some(cache.clone())).unwrap();
    let service = NoteService::open_system(&vault, Some(cache)).unwrap();

    // ---- seed a realistic vault ----
    let target = service
        .create(
            CreateInput {
                title: "Embed Target".into(),
                body: "# Target Heading\n\nTarget intro paragraph.\n\n## Section Two\nSection body.\n\nA block to embed. ^blk-1\n".into(),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let rev = service.read_by_id(&target.note.id).unwrap().revision;
    service
        .trust(
            &target.note.id,
            &rev,
            TrustInput {
                trusted: true,
                basis: Some("fixture".into()),
            },
            &WriteContext::human(),
        )
        .unwrap();
    let _loop_a = service
        .create(
            CreateInput {
                title: "Loop A".into(),
                body: "A embeds B\n\n![[Loop B]]\n".into(),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let _loop_b = service
        .create(
            CreateInput {
                title: "Loop B".into(),
                body: "B embeds A\n\n![[Loop A]]\n".into(),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let _untrusted = service
        .create(
            CreateInput {
                title: "Untrusted Clip".into(),
                body: "verified but not trusted".into(),
                verified: true,
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let _expired = service
        .create(
            CreateInput {
                title: "Expired Fact".into(),
                body: "expired content".into(),
                verified: true,
                expires_at: Some(chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap()),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let sink_body = "# Kitchen Sink\n\nParagraph with **bold**, *italic*, `code`, ~~strike~~, [internal](embed-target.md), [[Embed Target|别名]], [[Missing Note]], [ext](https://example.test/x), [bad](javascript:alert(1)), ![pic](https://example.test/p.png), <span>raw html</span> and a trailing block id. ^para-1\n\n## Heading Two\n\n- bullet one\n- bullet two with [[Embed Target#Target Heading]]\n\n1. first\n2. second\n\n- [ ] unchecked task\n- [x] checked task\n\n```rust\nfn main() { println!(\"hi\"); }\n```\n\n> quoted line one\n> quoted line two\n\n| Name | Count | Note |\n| :--- | ---: | :---: |\n| alpha | 1 | hello |\n| beta | 2 | world |\n\n<script>alert('xss')</script>\n\n    indented code block\n    second line\n\n![[Embed Target]]\n\n![[Embed Target#^blk-1]]\n\n![[Embed Target#Section Two]]\n\n![[Missing Note]]\n\n![[Loop A]]\n\n---\n\nTail paragraph. ^tail-1\n";
    let sink = service
        .create(
            CreateInput {
                title: "Kitchen Sink".into(),
                body: sink_body.into(),
                tags: vec!["rust".into(), "gui".into()],
                verified: true,
                verification_basis: Some("manual fixture".into()),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let sink_rev = service.read_by_id(&sink.note.id).unwrap().revision;
    service
        .trust(
            &sink.note.id,
            &sink_rev,
            TrustInput {
                trusted: true,
                basis: Some("fixture review".into()),
            },
            &WriteContext::human(),
        )
        .unwrap();
    let sink_path = sink.note.path.clone();
    let archive_me = service
        .create(
            CreateInput {
                title: "Archive Me".into(),
                body: "archive candidate\n".into(),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let archive_me_id = archive_me.note.id.clone();
    let archive_me_path = archive_me.note.path.clone();
    // Unmanaged raw file (with raw HTML) to exercise parse warnings.
    std::fs::write(
        vault.join("notes/raw-unmanaged.md"),
        "<script>alert(1)</script>\n",
    )
    .unwrap();

    let runtime = DesktopRuntime::with_backends(
        service.clone(),
        RuntimePaths::custom(dir.path().join("config")),
        Arc::new(NoopNotifier),
        Arc::new(NoopAutostart),
    )
    .unwrap();
    let ctx = egui::Context::default();
    let mut app = NoteApp::new_headless(&ctx, runtime);
    let mut frames = 0usize;
    let render = |app: &mut NoteApp, frames: &mut usize, count: usize| {
        for _ in 0..count {
            let input = frame_input();
            let mut output = ctx.run_ui(input, |ui| app.render_ui(ui, &ctx));
            // Headless: nobody uploads textures, so discard the font-atlas deltas
            // explicitly (epaint panics if a non-empty TexturesDelta is dropped).
            output.textures_delta.clear();
            *frames += 1;
        }
    };

    // 1. Empty state + every top-level view before opening a note.
    render(&mut app, &mut frames, 2);
    for view in View::ALL {
        app.view = view;
        render(&mut app, &mut frames, 2);
    }
    assert!(
        app.pump_refresh(Duration::from_secs(20)),
        "initial background refresh must settle"
    );
    assert!(!app.is_refreshing());
    assert!(
        app.refresh_worker.is_some(),
        "tests exercise the real background worker, not the sync fallback"
    );
    assert!(
        app.all_items.len() >= 5,
        "vault items collected: {}",
        app.all_items.len()
    );

    // 2. Open the kitchen sink note and exercise all editor modes.
    app.view = View::Notes;
    assert!(app.open_note_by_path(&sink_path, None), "open sink note");
    render(&mut app, &mut frames, 2);

    // 2a. Unsaved edits are protected: verify / trust / metadata-only save /
    // move are refused (with a visible error) while the buffer is dirty, and the
    // buffer keeps its content.
    let task_index = app
        .session
        .as_ref()
        .unwrap()
        .buffer
        .doc()
        .blocks
        .iter()
        .position(|b| {
            matches!(
                b.kind,
                note_desktop::markdown_blocks::BlockKind::TaskList { .. }
            )
        })
        .expect("task list block");
    app.session
        .as_mut()
        .unwrap()
        .buffer
        .toggle_task(task_index, 0);
    let dirty_body = app.session.as_ref().unwrap().buffer.body();
    app.verify_form.basis = "guard test".into();
    app.submit_verify();
    assert!(app.verify_error.as_deref().unwrap_or("").contains("未保存"));
    app.submit_trust(true);
    assert!(app.trust_error.as_deref().unwrap_or("").contains("未保存"));
    app.metadata_error = None;
    app.save_metadata_only();
    assert!(
        app.metadata_error
            .as_deref()
            .unwrap_or("")
            .contains("正文有未保存修改")
    );
    app.move_ui.new_path = "notes/elsewhere.md".into();
    app.move_current();
    assert!(
        app.move_ui
            .error
            .as_deref()
            .unwrap_or("")
            .contains("未保存")
    );
    app.begin_delete_confirmation();
    app.confirm_delete();
    assert!(app.delete_error.as_deref().unwrap_or("").contains("未保存"));
    app.cancel_delete_confirmation();
    app.delete_error = None;
    assert_eq!(app.session.as_ref().unwrap().buffer.body(), dirty_body);
    assert!(app.session.as_ref().unwrap().buffer.is_dirty());
    // Explicit discard restores the clean baseline and clears the guard errors.
    app.discard_unsaved_changes();
    app.verify_error = None;
    app.trust_error = None;
    app.metadata_error = None;
    app.move_ui.error = None;
    assert!(!app.session.as_ref().unwrap().buffer.is_dirty());
    render(&mut app, &mut frames, 2);

    for mode in [EditorMode::Preview, EditorMode::Wysiwyg, EditorMode::Source] {
        app.switch_editor_mode(mode);
        render(&mut app, &mut frames, 2);
    }
    // WYSIWYG: enter edit mode for every block index (exercises every block editor).
    app.switch_editor_mode(EditorMode::Wysiwyg);
    let block_count = app.session.as_ref().unwrap().buffer.doc().blocks.len();
    assert!(block_count >= 8);
    for index in 0..block_count {
        app.editing_block = Some(index);
        render(&mut app, &mut frames, 1);
    }
    app.editing_block = None;
    render(&mut app, &mut frames, 1);

    // Source mode edit + switching back.
    app.switch_editor_mode(EditorMode::Source);
    app.session
        .as_mut()
        .unwrap()
        .buffer
        .source_text_mut()
        .push_str("\nAppended in source mode.\n");
    render(&mut app, &mut frames, 2);
    app.switch_editor_mode(EditorMode::Wysiwyg);
    render(&mut app, &mut frames, 2);

    // 3. Metadata form errors, verify/trust error banners, delete confirm, new note dialog.
    app.metadata_error = Some("review_after 日期无效".into());
    app.verify_error = Some("复核策略与自定义复核日期只能二选一".into());
    app.trust_error = Some("提升为可信必须填写评审依据".into());
    app.verify_form.basis = "checked".into();
    app.verify_form.review_after = "2030-01-01".into();
    app.verify_form.expires_action =
        note_desktop::metadata_form::ExpiresAction::Set("2031-01-01".into());
    app.begin_delete_confirmation();
    app.delete_error = Some("删除失败：REVISION_CONFLICT（示例错误）".into());
    render(&mut app, &mut frames, 2);
    app.cancel_delete_confirmation();
    app.delete_error = None;
    app.metadata_error = None;
    app.verify_error = None;
    app.trust_error = None;
    app.new_note_open = true;
    render(&mut app, &mut frames, 2);
    app.new_note_error = Some("新建失败：INVALID_INPUT: title must not be empty".into());
    render(&mut app, &mut frames, 1);
    app.new_note_open = false;
    // Export result banners.
    app.export_current();
    render(&mut app, &mut frames, 2);
    assert!(
        matches!(app.export_result, Some(Ok(_))),
        "export should succeed: {:?}",
        app.export_result
    );
    // Move report rendering.
    app.move_ui.report = Some(note_desktop::app::MoveReportView {
        old_path: "notes/old.md".into(),
        new_path: "notes/new.md".into(),
        updated: vec!["notes/linker.md".into()],
        failed: vec![(
            "notes/locked.md".into(),
            "BUSY".into(),
            "source note changed".into(),
        )],
        warnings: vec!["index update deferred".into()],
    });
    render(&mut app, &mut frames, 1);

    // 4. Conflict UI: external change while dirty -> conflict panel + diff; cancel; reload.
    if let Some(index) = app
        .session
        .as_ref()
        .unwrap()
        .buffer
        .doc()
        .blocks
        .iter()
        .position(|b| {
            matches!(
                b.kind,
                note_desktop::markdown_blocks::BlockKind::TaskList { .. }
            )
        })
    {
        app.session.as_mut().unwrap().buffer.toggle_task(index, 0);
    }
    let full_path = vault.join(&sink_path);
    let raw = std::fs::read_to_string(&full_path).unwrap();
    std::fs::write(
        &full_path,
        raw.replace("Tail paragraph.", "Tail paragraph changed externally."),
    )
    .unwrap();
    app.sync_open_note_external();
    assert!(
        app.session.as_ref().unwrap().conflict.is_some(),
        "dirty external change creates conflict"
    );
    render(&mut app, &mut frames, 2);
    app.conflict_show_diff = true;
    render(&mut app, &mut frames, 2);
    app.resolve_conflict(ConflictChoice::Cancel);
    render(&mut app, &mut frames, 1);
    app.resolve_conflict(ConflictChoice::Reload);
    render(&mut app, &mut frames, 2);
    assert!(app.session.as_ref().unwrap().conflict.is_none());

    // 5. Lease banner + takeover rendering.
    let lease_id = service
        .read_by_id(&sink.note.id)
        .unwrap()
        .metadata
        .unwrap()
        .id;
    let grant = service.lease_acquire(&lease_id, Some(600)).unwrap();
    app.session.as_mut().unwrap().refresh_lease(&service);
    assert!(app.session.as_ref().unwrap().lease.is_some());
    render(&mut app, &mut frames, 2);
    app.take_over_lease();
    render(&mut app, &mut frames, 2);
    let _ = grant;

    // 6. Review view with every filter chip state. A duplicate-id copy of the
    // sink note is added now (it would make id-based lookup ambiguous, so it is
    // created only after the id-based lease/export steps above).
    let _ = std::fs::copy(
        vault.join(&sink_path),
        vault.join("notes/kitchen-sink-copy.md"),
    );
    app.refresh_all();
    assert!(
        app.pump_refresh(Duration::from_secs(20)),
        "background refresh after vault change must settle"
    );
    assert!(
        app.review
            .items
            .iter()
            .any(|item| item.category == note_desktop::browse::ReviewCategory::DuplicateId),
        "refreshed review must include the duplicate id copy"
    );
    app.view = View::Review;
    for filter in [
        ReviewFilter::All,
        ReviewFilter::LinkStructure,
        ReviewFilter::Category(note_desktop::browse::ReviewCategory::Expired),
        ReviewFilter::Category(note_desktop::browse::ReviewCategory::Untrusted),
        ReviewFilter::Category(note_desktop::browse::ReviewCategory::DuplicateId),
        ReviewFilter::Category(note_desktop::browse::ReviewCategory::IndexIssue),
    ] {
        app.review_filter = filter;
        render(&mut app, &mut frames, 1);
    }

    // 7. Graph view: full / neighborhood, circle / grid, tag filter, broken refs toggle.
    app.view = View::Graph;
    for (layout, neighborhood, tag, show_isolated, show_broken) in [
        (GraphLayout::Circle, false, "", true, true),
        (GraphLayout::Grid, false, "rust", true, true),
        (GraphLayout::Circle, true, "", true, true),
        (GraphLayout::Grid, true, "", false, false),
    ] {
        app.graph_filter.layout = layout;
        app.graph_filter.neighborhood = neighborhood;
        app.graph_filter.tag = tag.to_string();
        app.graph_filter.show_isolated = show_isolated;
        app.graph_filter.show_broken = show_broken;
        app.refresh_graph();
        render(&mut app, &mut frames, 2);
    }

    // 8. Notifications: submit a non-blocking patrol request; the runtime
    // scheduler thread runs it and completion arrives via poll_events (tick).
    app.request_patrol_now();
    assert!(app.patrol_error.is_none(), "{:?}", app.patrol_error);
    assert!(
        app.patrol_in_flight(),
        "in-flight hint is set until the completion event is polled"
    );
    assert!(
        app.runtime.recent_patrol().is_none(),
        "request returns before the scheduler result is mirrored; mirrors only refresh in poll_events"
    );
    app.view = View::Notifications;
    // Renders the in-flight indicator without waiting for the patrol.
    render(&mut app, &mut frames, 1);
    let patrol_deadline = std::time::Instant::now() + Duration::from_secs(20);
    while app.patrol_in_flight() && std::time::Instant::now() < patrol_deadline {
        app.tick(&ctx);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        !app.patrol_in_flight(),
        "patrol completion/error event must be polled"
    );
    assert!(
        app.runtime.recent_patrol().is_some(),
        "recent_patrol mirror is updated by poll_events"
    );
    assert!(app.patrol_error.is_none(), "{:?}", app.patrol_error);
    render(&mut app, &mut frames, 3);
    assert!(
        app.pump_refresh(Duration::from_secs(20)),
        "post-patrol background refresh settles"
    );
    assert!(
        !app.runtime.notifications().is_empty(),
        "patrol produced in-app notifications"
    );

    // 9. Settings view with populated forms and a patrol run record.
    app.view = View::Settings;
    app.http_form.enabled = true;
    app.http_form.bearer_token = "note_fixture_token_for_ui_render_only".into();
    app.http_form.show_token = true;
    app.http_form.write_enabled = true;
    app.http_form.allow_remote_without_tls = true;
    app.http_form.tls_cert_path = "certs/cert.pem".into();
    app.http_form.tls_key_path = "certs/key.pem".into();
    app.background_form.tray_resident = true;
    app.background_form.patrol_enabled = true;
    app.background_form.daily_hour = 23;
    app.background_form.daily_minute = 59;
    app.background_form.scope_link_structure = true;
    app.background_form.include_titles_in_notifications = true;
    app.settings_error = Some("HTTP 启动失败示例".into());
    app.stdio_error = Some("保存失败示例".into());
    app.patrol_error = Some("巡检失败示例".into());
    render(&mut app, &mut frames, 3);
    app.settings_error = None;
    app.stdio_error = None;
    app.patrol_error = None;
    app.settings_ok = Some("设置已保存".into());
    app.stdio_ok = Some("stdio 已保存".into());
    app.notif_message = Some("已标为已读".into());
    app.background_form.schedule_mode = note_desktop::runtime_glue::ScheduleMode::Interval;
    app.background_form.interval_minutes = 30;
    render(&mut app, &mut frames, 2);

    // 10. Unmanaged note (missing frontmatter / raw HTML) rendering in Preview/Wysiwyg.
    app.view = View::Notes;
    app.open_note_by_path("notes/raw-unmanaged.md", None);
    render(&mut app, &mut frames, 2);
    app.switch_editor_mode(EditorMode::Wysiwyg);
    app.editing_block = Some(0);
    render(&mut app, &mut frames, 2);

    // 11. Archive keeps the note in the vault with status=archived and is safe
    // with pending edits (they are saved in the same update).
    app.view = View::Notes;
    app.editing_block = None;
    assert!(app.open_note_by_path(&archive_me_path, None));
    render(&mut app, &mut frames, 1);
    if let Some(block) = app
        .session
        .as_mut()
        .unwrap()
        .buffer
        .doc_mut()
        .blocks
        .first_mut()
        && let note_desktop::markdown_blocks::BlockKind::Paragraph { text } = &mut block.kind
    {
        *text = "archived with pending edit".into();
        block.edited = true;
    }
    app.archive_current();
    let archived = service.read_by_id(&archive_me_id).unwrap();
    assert_eq!(
        archived.metadata.as_ref().unwrap().status,
        note_core::model::NoteStatus::Archived,
        "archive saves status=archived"
    );
    assert_eq!(archived.body, "archived with pending edit\n");
    render(&mut app, &mut frames, 2);

    // Keep clippy quiet about intentionally unused helpers.
    let _ = PatrolScope::default();
    assert!(
        app.pump_refresh(Duration::from_secs(20)),
        "final background refresh settles"
    );
    app.runtime.shutdown();
    assert!(frames > 80, "exercised many headless frames: {frames}");
}
