//! Regression tests for the independent review findings: lifecycle dirty
//! checks, conflict copy metadata, idempotent delete retry, reload failure
//! reporting, tray degradation, same-revision derived refresh, background
//! refresh worker and background-settings failure drafts.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use note_core::model::{Actor, CreateInput, NoteKind, NoteStatus, UpdateInput, WriteContext};
use note_core::service::{NoteService, ReadResult};
use note_desktop::app::{
    CloseDecision, ConfirmChoice, DeleteIntent, ExitRequest, HiddenStartGate, NoteApp,
    PendingConfirm, decide_close_request, decide_exit_request, enforce_hidden_start_visibility,
};
use note_desktop::browse::TrustFilter;
use note_desktop::editor::EditorMode;
use note_desktop::markdown_blocks::BlockKind;
use note_desktop::runtime_glue::ScheduleMode;
use note_desktop::session::ConflictChoice;
use note_runtime::DesktopRuntime;
use note_runtime::autostart::AutostartBackend;
use note_runtime::notifier::SystemNotifier;
use note_runtime::settings::RuntimePaths;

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

/// Autostart backend that always rejects enable/disable (simulates a registry
/// or permission failure when saving background settings).
struct FailingAutostart;
impl AutostartBackend for FailingAutostart {
    fn set_enabled(&self, _enabled: bool) -> Result<(), String> {
        Err("simulated autostart registry failure".to_string())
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

fn render(app: &mut NoteApp, ctx: &egui::Context, frames: usize) {
    for _ in 0..frames {
        let input = frame_input();
        let mut output = ctx.run_ui(input, |ui| app.render_ui(ui, ctx));
        output.textures_delta.clear();
    }
}

/// Collect the values of `ViewportCommand::Visible(..)` from a frame's root
/// viewport output (exactly what an eframe backend receives and applies).
fn visible_commands(output: &egui::FullOutput) -> Vec<bool> {
    output
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|viewport| {
            viewport
                .commands
                .iter()
                .filter_map(|command| match command {
                    egui::ViewportCommand::Visible(visible) => Some(*visible),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

struct TestEnv {
    _dir: tempfile::TempDir,
    vault: PathBuf,
    service: NoteService,
    config_dir: PathBuf,
    ctx: egui::Context,
}

impl TestEnv {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("vault");
        let cache = dir.path().join("cache");
        NoteService::init(&vault, Some("UTC".into()), Some(cache.clone())).unwrap();
        let service = NoteService::open_system(&vault, Some(cache)).unwrap();
        let config_dir = dir.path().join("config");
        Self {
            _dir: dir,
            vault,
            service,
            config_dir,
            ctx: egui::Context::default(),
        }
    }

    fn runtime_with(&self, autostart: Arc<dyn AutostartBackend>) -> DesktopRuntime {
        DesktopRuntime::with_backends(
            self.service.clone(),
            RuntimePaths::custom(self.config_dir.clone()),
            Arc::new(NoopNotifier),
            autostart,
        )
        .unwrap()
    }

    fn runtime(&self) -> DesktopRuntime {
        self.runtime_with(Arc::new(NoopAutostart))
    }

    fn app(&self) -> NoteApp {
        let mut app = NoteApp::new_headless(&self.ctx, self.runtime());
        assert!(
            app.pump_refresh(Duration::from_secs(20)),
            "initial refresh must settle"
        );
        app
    }

    fn create(&self, title: &str, body: &str) -> (String, String) {
        let created = self
            .service
            .create(
                CreateInput {
                    title: title.into(),
                    body: body.into(),
                    ..CreateInput::default()
                },
                Actor::Human,
            )
            .unwrap();
        (created.note.id, created.note.path)
    }
}

fn edit_first_paragraph(app: &mut NoteApp, new_text: &str) {
    app.switch_editor_mode(EditorMode::Wysiwyg);
    let session = app.session.as_mut().expect("an open session");
    if let Some(block) = session.buffer.doc_mut().blocks.first_mut()
        && let BlockKind::Paragraph { text } = &mut block.kind
    {
        *text = new_text.to_string();
        block.edited = true;
        return;
    }
    panic!("first block is not a paragraph");
}

fn open_and_settle(app: &mut NoteApp, path: &str) {
    assert!(app.open_note_by_path(path, None), "open {path}");
    assert!(
        app.pump_refresh(Duration::from_secs(20)),
        "refresh after opening {path} must settle"
    );
}

fn find_note_by_title(service: &NoteService, title: &str) -> ReadResult {
    let graph = service.graph().unwrap();
    for node in &graph.nodes {
        if let Ok(read) = service.read_by_path(&node.path)
            && read
                .metadata
                .as_ref()
                .is_some_and(|meta| meta.title == title)
        {
            return read;
        }
    }
    panic!(
        "no note titled {title:?}; existing: {:?}",
        graph
            .nodes
            .iter()
            .map(|node| node.path.clone())
            .collect::<Vec<_>>()
    );
}

// ---------------------------------------------------------------------------
// High 1: lifecycle dirty checks
// ---------------------------------------------------------------------------

#[test]
fn close_and_exit_decisions_protect_unsaved_work_and_never_hide_without_tray() {
    // explicit exit always closes
    assert_eq!(
        decide_close_request(true, true, true, true),
        CloseDecision::AllowClose
    );
    // background required + tray available: hide, keeping the buffer
    assert_eq!(
        decide_close_request(false, true, true, true),
        CloseDecision::HideToTray
    );
    assert_eq!(
        decide_close_request(false, true, true, false),
        CloseDecision::HideToTray
    );
    // tray unavailable: never hide; dirty -> confirm, clean -> exit
    assert_eq!(
        decide_close_request(false, true, false, true),
        CloseDecision::ConfirmExit
    );
    assert_eq!(
        decide_close_request(false, true, false, false),
        CloseDecision::AllowClose
    );
    // no background requirement: dirty -> confirm, clean -> exit
    assert_eq!(
        decide_close_request(false, false, true, true),
        CloseDecision::ConfirmExit
    );
    assert_eq!(
        decide_close_request(false, false, true, false),
        CloseDecision::AllowClose
    );
    assert_eq!(
        decide_close_request(false, false, false, true),
        CloseDecision::ConfirmExit
    );
    assert_eq!(decide_exit_request(true), ExitRequest::ConfirmExit);
    assert_eq!(decide_exit_request(false), ExitRequest::ExitNow);
}

#[test]
fn exit_request_saves_then_exits_only_after_confirmation() {
    let env = TestEnv::new();
    let (id, path) = env.create("Exit Confirm", "original paragraph\n");
    let mut app = env.app();
    open_and_settle(&mut app, &path);
    edit_first_paragraph(&mut app, "local edited before exit");
    assert!(app.any_dirty());

    app.request_exit(&env.ctx);
    assert_eq!(app.pending_confirm, Some(PendingConfirm::Exit));
    assert!(!app.explicit_exit, "must not exit before the user chooses");
    assert!(app.session.is_some());
    // Dialog renders in headless UI.
    render(&mut app, &env.ctx, 2);
    assert_eq!(app.pending_confirm, Some(PendingConfirm::Exit));

    app.apply_confirm_choice(&env.ctx, ConfirmChoice::Save);
    assert!(app.pending_confirm.is_none());
    assert!(app.pending_confirm_error.is_none());
    assert!(
        app.explicit_exit,
        "exit happens only after a successful save"
    );
    let disk = env.service.read_by_id(&id).unwrap();
    assert_eq!(disk.body, "local edited before exit\n");
    assert!(
        app.runtime.run_patrol_now().is_err(),
        "runtime services must be shut down after the actual exit"
    );
}

#[test]
fn exit_request_failed_save_never_exits_and_discard_exits() {
    let env = TestEnv::new();
    let (id, path) = env.create("Exit Conflict", "original paragraph\n");
    let mut app = env.app();
    open_and_settle(&mut app, &path);
    edit_first_paragraph(&mut app, "local dirty survives failed exit");
    // Another writer changes the note after we loaded it -> our save conflicts.
    let rev = env.service.read_by_id(&id).unwrap().revision;
    env.service
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("other writer while exiting\n".into()),
                ..UpdateInput::default()
            },
            &WriteContext::ai(None),
        )
        .unwrap();

    app.request_exit(&env.ctx);
    assert_eq!(app.pending_confirm, Some(PendingConfirm::Exit));
    render(&mut app, &env.ctx, 2);
    app.apply_confirm_choice(&env.ctx, ConfirmChoice::Save);
    assert_eq!(
        app.pending_confirm,
        Some(PendingConfirm::Exit),
        "a conflicting save must keep the exit dialog open"
    );
    let dialog_error = app.pending_confirm_error.clone().expect("dialog error");
    assert!(dialog_error.contains("保存失败"), "{dialog_error}");
    assert!(dialog_error.contains("未退出"), "{dialog_error}");
    assert!(!app.explicit_exit, "failed save must never exit");
    assert!(app.session.is_some());
    assert!(app.session.as_ref().unwrap().conflict.is_some());
    assert_eq!(
        app.session.as_ref().unwrap().buffer.body(),
        "local dirty survives failed exit\n"
    );
    assert_eq!(
        env.service.read_by_id(&id).unwrap().body,
        "other writer while exiting\n",
        "disk is never overwritten by the failed exit save"
    );
    // Error banner renders inside the dialog without panicking.
    render(&mut app, &env.ctx, 2);

    app.apply_confirm_choice(&env.ctx, ConfirmChoice::Cancel);
    assert!(app.pending_confirm.is_none());
    assert!(app.session.as_ref().unwrap().conflict.is_some());
    assert_eq!(
        app.session.as_ref().unwrap().buffer.body(),
        "local dirty survives failed exit\n"
    );
    assert!(!app.explicit_exit);

    // Explicit discard may now exit.
    app.request_exit(&env.ctx);
    assert_eq!(app.pending_confirm, Some(PendingConfirm::Exit));
    app.apply_confirm_choice(&env.ctx, ConfirmChoice::Discard);
    assert!(app.pending_confirm.is_none());
    assert!(app.explicit_exit);
    assert_eq!(
        env.service.read_by_id(&id).unwrap().body,
        "other writer while exiting\n"
    );
    assert!(app.runtime.run_patrol_now().is_err());
}

#[test]
fn metadata_only_draft_triggers_exit_confirm_and_cancel_keeps_it() {
    let env = TestEnv::new();
    let (_id, path) = env.create("Meta Draft Exit", "body stays clean\n");
    let mut app = env.app();
    open_and_settle(&mut app, &path);
    app.metadata_form.as_mut().unwrap().summary = "unsaved metadata only".into();
    assert!(!app.session.as_ref().unwrap().buffer.is_dirty());
    assert!(app.any_dirty(), "metadata draft counts as unsaved work");
    app.request_exit(&env.ctx);
    assert_eq!(app.pending_confirm, Some(PendingConfirm::Exit));
    assert!(!app.explicit_exit);
    app.apply_confirm_choice(&env.ctx, ConfirmChoice::Cancel);
    assert!(app.pending_confirm.is_none());
    assert_eq!(
        app.metadata_form.as_ref().unwrap().summary.as_str(),
        "unsaved metadata only"
    );
    assert!(!app.explicit_exit);
    app.runtime.shutdown();
}

#[test]
fn reload_dirty_note_requires_confirmation_save_discard_and_conflict_handling() {
    let env = TestEnv::new();
    let (id, path) = env.create("Reload Target", "disk paragraph\n");
    let mut app = env.app();
    open_and_settle(&mut app, &path);

    // Clean reload is immediate (no dialog).
    app.request_reload_current();
    assert!(app.pending_confirm.is_none());
    assert!(
        app.pump_refresh(Duration::from_secs(20)),
        "clean reload refresh settles"
    );

    // Dirty body + metadata draft: reload must NOT drop them silently.
    edit_first_paragraph(&mut app, "local body draft");
    app.metadata_form.as_mut().unwrap().summary = "local meta draft".into();
    app.request_reload_current();
    assert_eq!(app.pending_confirm, Some(PendingConfirm::Reload));
    assert!(app.session.as_ref().unwrap().buffer.is_dirty());
    assert_eq!(
        app.metadata_form.as_ref().unwrap().summary.as_str(),
        "local meta draft"
    );
    render(&mut app, &env.ctx, 2);
    assert_eq!(app.pending_confirm, Some(PendingConfirm::Reload));

    // Save + reload: both body and metadata draft are saved first.
    app.apply_confirm_choice(&env.ctx, ConfirmChoice::Save);
    assert!(app.pending_confirm.is_none());
    assert!(app.pending_confirm_error.is_none());
    let disk = env.service.read_by_id(&id).unwrap();
    assert_eq!(disk.body, "local body draft\n");
    assert_eq!(
        disk.metadata.as_ref().unwrap().summary.as_deref(),
        Some("local meta draft")
    );
    assert!(!app.any_dirty());
    assert!(app.pump_refresh(Duration::from_secs(20)));

    // Dirty again; Discard + reload restores disk and drops both drafts.
    edit_first_paragraph(&mut app, "body to discard");
    app.metadata_form.as_mut().unwrap().summary = "meta to discard".into();
    app.request_reload_current();
    assert_eq!(app.pending_confirm, Some(PendingConfirm::Reload));
    app.apply_confirm_choice(&env.ctx, ConfirmChoice::Discard);
    assert!(app.pending_confirm.is_none());
    assert_eq!(
        app.session.as_ref().unwrap().buffer.body(),
        "local body draft\n"
    );
    assert!(!app.session.as_ref().unwrap().buffer.is_dirty());
    assert_eq!(
        app.metadata_form.as_ref().unwrap().summary.as_str(),
        "local meta draft",
        "metadata form resets to the reloaded disk version"
    );
    assert!(!app.any_dirty());
    assert_eq!(
        env.service.read_by_id(&id).unwrap().body,
        "local body draft\n"
    );
    assert!(app.pump_refresh(Duration::from_secs(20)));

    // Save failure on reload: conflict is surfaced, dialog stays open, both
    // body and metadata draft survive and the disk is untouched.
    edit_first_paragraph(&mut app, "keep this body on failed reload save");
    app.metadata_form.as_mut().unwrap().summary = "keep this meta on failed reload".into();
    let rev = env.service.read_by_id(&id).unwrap().revision;
    env.service
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("other writer reload conflict\n".into()),
                ..UpdateInput::default()
            },
            &WriteContext::ai(None),
        )
        .unwrap();
    app.request_reload_current();
    assert_eq!(app.pending_confirm, Some(PendingConfirm::Reload));
    app.apply_confirm_choice(&env.ctx, ConfirmChoice::Save);
    assert_eq!(
        app.pending_confirm,
        Some(PendingConfirm::Reload),
        "failed reload save keeps the dialog open"
    );
    let err = app.pending_confirm_error.clone().expect("dialog error");
    assert!(
        err.contains("保存失败") && err.contains("未重新加载"),
        "{err}"
    );
    assert!(app.session.as_ref().unwrap().conflict.is_some());
    assert_eq!(
        app.session.as_ref().unwrap().buffer.body(),
        "keep this body on failed reload save\n"
    );
    assert_eq!(
        app.metadata_form.as_ref().unwrap().summary.as_str(),
        "keep this meta on failed reload"
    );
    assert_eq!(
        env.service.read_by_id(&id).unwrap().body,
        "other writer reload conflict\n"
    );
    render(&mut app, &env.ctx, 2);
    app.apply_confirm_choice(&env.ctx, ConfirmChoice::Cancel);
    assert!(app.pending_confirm.is_none());
    assert!(app.session.as_ref().unwrap().conflict.is_some());
    assert_eq!(
        app.metadata_form.as_ref().unwrap().summary.as_str(),
        "keep this meta on failed reload"
    );
    app.runtime.shutdown();
}

#[test]
fn reload_confirm_failure_keeps_dialog_and_local_buffer_without_false_success() {
    let env = TestEnv::new();
    let (_id, path) = env.create("Reload Read Failure", "disk paragraph\n");
    let mut app = env.app();
    open_and_settle(&mut app, &path);
    edit_first_paragraph(&mut app, "dirty local kept on failed reload");
    app.request_reload_current();
    assert_eq!(app.pending_confirm, Some(PendingConfirm::Reload));
    // The file disappears before the user confirms discard + reload.
    std::fs::remove_file(env.vault.join(&path)).unwrap();
    app.apply_confirm_choice(&env.ctx, ConfirmChoice::Discard);
    assert_eq!(
        app.pending_confirm,
        Some(PendingConfirm::Reload),
        "failed reload keeps the confirmation open"
    );
    let err = app
        .pending_confirm_error
        .clone()
        .expect("reload error shown");
    assert!(err.contains("重新加载失败"), "{err}");
    assert!(err.contains("NOT_FOUND") || err.contains("不存在"), "{err}");
    assert!(err.contains("仍保留"), "{err}");
    let status = app.status_message.clone().unwrap_or_default();
    assert!(
        status.contains("重新加载失败") && !status.contains("已放弃未保存的修改"),
        "status must not claim a successful reload: {status}"
    );
    // Session + dirty buffer stay intact (not closed, not reset).
    let session = app.session.as_ref().expect("session kept");
    assert!(session.buffer.is_dirty());
    assert_eq!(session.buffer.body(), "dirty local kept on failed reload\n");
    app.apply_confirm_choice(&env.ctx, ConfirmChoice::Cancel);
    assert!(app.pending_confirm.is_none());
    assert_eq!(
        app.session.as_ref().unwrap().buffer.body(),
        "dirty local kept on failed reload\n"
    );
    app.runtime.shutdown();
}

// ---------------------------------------------------------------------------
// High 2 + Medium 5: copy carries metadata draft; reload failure reported
// ---------------------------------------------------------------------------

#[test]
fn app_keep_my_copy_preserves_latest_body_and_metadata_draft_then_reloads_original() {
    let env = TestEnv::new();
    let (id, path) = env.create("App Copy Original", "base paragraph\n");
    let mut app = env.app();
    open_and_settle(&mut app, &path);
    edit_first_paragraph(&mut app, "app local body");
    {
        let form = app.metadata_form.as_mut().unwrap();
        form.title = "App Local Draft".into();
        form.summary = "app summary before conflict".into();
        form.kind = NoteKind::Project;
        form.status = NoteStatus::Deprecated;
        form.tags = "t1, t2".into();
        form.applies_to = "scope-a".into();
        form.sources = "src-a".into();
        form.review_after = "2032-02-03".into();
        form.expires_at = "2032-12-31".into();
    }
    // Another writer changes the note after we loaded it.
    let rev = env.service.read_by_id(&id).unwrap().revision;
    env.service
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("other writer app body\n".into()),
                ..UpdateInput::default()
            },
            &WriteContext::ai(None),
        )
        .unwrap();
    assert!(
        !app.save_body_and_metadata(),
        "conflicting save is rejected"
    );
    let info = app
        .session
        .as_ref()
        .unwrap()
        .conflict
        .clone()
        .expect("conflict");
    assert_eq!(info.local_body, "app local body\n");
    assert_eq!(
        info.local_metadata.as_ref().map(|f| f.title.as_str()),
        Some("App Local Draft"),
        "conflict snapshot carries the metadata draft"
    );

    // Edit the draft again after the conflict appeared; resolving must carry
    // the latest values, not the snapshot from the first failed save.
    app.metadata_form.as_mut().unwrap().summary = "latest summary after conflict".into();
    app.resolve_conflict(ConflictChoice::KeepMineAsCopy);
    assert!(app.session.as_ref().unwrap().conflict.is_none());
    assert!(app.conflict_error.is_none(), "{:?}", app.conflict_error);
    assert!(app.metadata_error.is_none());

    let copy = find_note_by_title(&env.service, "App Local Draft（冲突副本）");
    let meta = copy.metadata.as_ref().unwrap();
    assert_eq!(copy.body, "app local body\n");
    assert_eq!(
        meta.summary.as_deref(),
        Some("latest summary after conflict")
    );
    assert_eq!(meta.kind, NoteKind::Project);
    assert_eq!(meta.status, NoteStatus::Deprecated);
    assert_eq!(meta.tags, vec!["t1".to_string(), "t2".to_string()]);
    assert_eq!(meta.applies_to, vec!["scope-a".to_string()]);
    assert_eq!(meta.sources, vec!["src-a".to_string()]);
    assert_eq!(
        meta.review_after,
        Some(chrono::NaiveDate::from_ymd_opt(2032, 2, 3).unwrap())
    );
    assert_eq!(
        meta.expires_at,
        Some(chrono::NaiveDate::from_ymd_opt(2032, 12, 31).unwrap())
    );

    // Original reloaded from disk; form reset to disk metadata, not the draft.
    let original = env.service.read_by_id(&id).unwrap();
    assert_eq!(original.body, "other writer app body\n");
    assert_eq!(
        app.session.as_ref().unwrap().buffer.body(),
        "other writer app body\n"
    );
    assert!(!app.any_dirty());
    assert!(
        app.metadata_form.as_ref().unwrap().summary.is_empty(),
        "form reset from reloaded original: {:?}",
        app.metadata_form
    );
    assert!(app.pump_refresh(Duration::from_secs(20)));
    app.runtime.shutdown();
}

#[test]
fn app_keep_my_copy_reload_failure_keeps_conflict_buffer_and_draft_with_honest_error() {
    let env = TestEnv::new();
    let (id, path) = env.create("Reload Race Original", "base paragraph\n");
    let mut app = env.app();
    open_and_settle(&mut app, &path);
    edit_first_paragraph(&mut app, "survives external delete");
    app.metadata_form.as_mut().unwrap().summary = "draft survives external delete".into();
    let rev = env.service.read_by_id(&id).unwrap().revision;
    env.service
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("other writer before delete\n".into()),
                ..UpdateInput::default()
            },
            &WriteContext::ai(None),
        )
        .unwrap();
    assert!(!app.save_body_and_metadata());
    assert!(app.session.as_ref().unwrap().conflict.is_some());

    // Race: the original file disappears before the user resolves.
    std::fs::remove_file(env.vault.join(&path)).unwrap();
    app.resolve_conflict(ConflictChoice::KeepMineAsCopy);

    let err = app.conflict_error.clone().expect("error must be shown");
    assert!(err.contains("重新加载失败"), "{err}");
    assert!(err.contains("NOT_FOUND") || err.contains("不存在"), "{err}");
    assert!(err.contains("仍保留"), "{err}");
    assert!(
        !err.contains("原笔记已从磁盘重新加载"),
        "must not claim successful reload: {err}"
    );
    let status = app.status_message.clone().unwrap_or_default();
    assert!(
        !status.contains("原笔记已从磁盘重新加载"),
        "status must not claim reload success: {status}"
    );
    assert!(
        app.session.as_ref().unwrap().conflict.is_some(),
        "conflict state is kept after copy creation"
    );
    assert_eq!(
        app.session.as_ref().unwrap().buffer.body(),
        "survives external delete\n"
    );
    assert_eq!(
        app.metadata_form.as_ref().unwrap().summary.as_str(),
        "draft survives external delete"
    );
    assert!(!env.vault.join(&path).exists());
    // The copy itself was saved with local body + metadata draft.
    let copy = find_note_by_title(&env.service, "Reload Race Original（冲突副本）");
    assert_eq!(copy.body, "survives external delete\n");
    assert_eq!(
        copy.metadata.as_ref().unwrap().summary.as_deref(),
        Some("draft survives external delete")
    );
    // Rendering the conflict + error still works; refresh does not clear it.
    assert!(app.pump_refresh(Duration::from_secs(20)));
    render(&mut app, &env.ctx, 2);
    assert!(app.session.as_ref().unwrap().conflict.is_some());
    assert!(app.conflict_error.is_some());
    app.runtime.shutdown();
}

// ---------------------------------------------------------------------------
// Medium 4: idempotent delete intent
// ---------------------------------------------------------------------------

#[test]
fn delete_intent_reuses_key_until_success_or_explicit_cancel() {
    let mut intent = DeleteIntent::default();
    assert_eq!(intent.key_for_attempt(|| "unused".into()), None);
    intent.arm(|| "key-1".to_string());
    assert!(intent.is_armed());
    assert_eq!(intent.key.as_deref(), Some("key-1"));

    // A failed attempt keeps confirmation armed and reuses the same key.
    intent.on_failure();
    assert!(intent.is_armed());
    assert_eq!(
        intent.key_for_attempt(|| "must-not-mint".to_string()),
        Some("key-1".to_string())
    );
    // A conflict leaves confirmation but keeps the key; re-arming reuses it.
    intent.on_conflict();
    assert!(!intent.is_armed());
    assert_eq!(intent.key.as_deref(), Some("key-1"));
    intent.arm(|| "must-not-mint".to_string());
    assert_eq!(
        intent.key_for_attempt(|| "must-not-mint".to_string()),
        Some("key-1".to_string())
    );
    // Re-arming while already armed also keeps the key.
    intent.arm(|| "must-not-mint".to_string());
    assert_eq!(intent.key.as_deref(), Some("key-1"));

    // Success clears the key; a later intent mints a new one.
    intent.on_success();
    assert!(!intent.is_armed());
    assert!(intent.key.is_none());
    intent.arm(|| "key-2".to_string());
    assert_eq!(intent.key.as_deref(), Some("key-2"));
    // Explicit cancel clears it; the next arm mints a fresh key.
    intent.clear();
    assert!(intent.key.is_none());
    intent.arm(|| "key-3".to_string());
    assert_eq!(intent.key.as_deref(), Some("key-3"));
}

#[test]
fn delete_retry_uses_same_key_for_idempotent_replay_and_rearms_after_conflict() {
    let env = TestEnv::new();
    let (replay_id, replay_path) = env.create("Delete Replay", "replay paragraph\n");
    let (conflict_id, conflict_path) = env.create("Delete Conflict", "conflict paragraph\n");
    let (_cancel_id, cancel_path) = env.create("Delete Cancel", "cancel paragraph\n");
    let mut app = env.app();

    // --- Scenario 1: first delete actually happened but the caller saw an
    // error; retry with the same key must idempotently report already_deleted.
    open_and_settle(&mut app, &replay_path);
    app.begin_delete_confirmation();
    let key = app.delete_intent.key.clone().expect("key minted on arm");
    assert_eq!(key.len(), 26, "ULID idempotency key");
    // A failing attempt (dirty guard) keeps armed + same key.
    edit_first_paragraph(&mut app, "dirty blocks delete");
    app.confirm_delete();
    assert!(app.delete_error.as_deref().unwrap_or("").contains("未保存"));
    assert!(app.delete_intent.is_armed());
    assert_eq!(app.delete_intent.key.as_deref(), Some(key.as_str()));
    app.discard_unsaved_changes();
    assert!(!app.any_dirty());
    // Simulate the core delete succeeding while the client lost the response.
    let rev = app.session.as_ref().unwrap().revision.clone();
    let direct = env
        .service
        .delete(&replay_id, &rev, &key, &WriteContext::human())
        .unwrap();
    assert!(direct.deleted && !direct.already_deleted);
    assert!(!env.vault.join(&replay_path).exists());
    // Retry from the still-open session with the SAME minted key.
    app.confirm_delete();
    assert!(
        app.session.is_none(),
        "idempotent replay closes the session"
    );
    assert!(!app.delete_intent.is_armed());
    assert!(app.delete_intent.key.is_none());
    assert!(
        app.status_message
            .as_deref()
            .unwrap_or("")
            .contains("幂等重放"),
        "{:?}",
        app.status_message
    );
    assert!(app.pump_refresh(Duration::from_secs(20)));

    // --- Scenario 2: revision conflict rejects delete; re-arming after
    // resolving reloads reuses the same key and succeeds.
    open_and_settle(&mut app, &conflict_path);
    app.begin_delete_confirmation();
    let conflict_key = app.delete_intent.key.clone().expect("key minted");
    let rev = env.service.read_by_id(&conflict_id).unwrap().revision;
    env.service
        .update(
            &conflict_id,
            &rev,
            UpdateInput {
                body: Some("other writer before delete\n".into()),
                ..UpdateInput::default()
            },
            &WriteContext::ai(None),
        )
        .unwrap();
    app.confirm_delete();
    assert!(
        app.delete_error.as_deref().unwrap_or("").contains("幂等键"),
        "{:?}",
        app.delete_error
    );
    assert!(!app.delete_intent.is_armed());
    assert_eq!(
        app.delete_intent.key.as_deref(),
        Some(conflict_key.as_str())
    );
    assert!(app.session.as_ref().unwrap().conflict.is_some());
    assert!(
        env.service.read_by_id(&conflict_id).is_ok(),
        "not deleted on conflict"
    );
    app.resolve_conflict(ConflictChoice::Reload);
    assert!(app.session.as_ref().unwrap().conflict.is_none());
    assert!(app.pump_refresh(Duration::from_secs(20)));
    app.begin_delete_confirmation();
    assert_eq!(
        app.delete_intent.key.as_deref(),
        Some(conflict_key.as_str()),
        "re-arming after conflict must reuse the same key"
    );
    app.confirm_delete();
    assert!(app.session.is_none());
    assert!(app.delete_intent.key.is_none());
    assert!(env.service.read_by_id(&conflict_id).is_err());

    // --- Scenario 3: explicit cancel forgets the key; next intent mints new.
    open_and_settle(&mut app, &cancel_path);
    app.begin_delete_confirmation();
    let first = app.delete_intent.key.clone().expect("key minted");
    app.cancel_delete_confirmation();
    assert!(!app.delete_intent.is_armed());
    assert!(app.delete_intent.key.is_none());
    assert!(
        env.service.read_by_path(&cancel_path).is_ok(),
        "cancel does not delete"
    );
    app.begin_delete_confirmation();
    let second = app.delete_intent.key.clone().expect("new key minted");
    assert_ne!(
        first, second,
        "explicit cancel must mint a fresh key next time"
    );
    app.cancel_delete_confirmation();
    app.runtime.shutdown();
}

// ---------------------------------------------------------------------------
// Medium 6: tray failure / hidden startup / no hiding without tray
// ---------------------------------------------------------------------------

#[test]
fn hidden_start_without_tray_shows_window_and_background_close_never_hides_without_tray() {
    let env = TestEnv::new();
    let (_id, path) = env.create("Hidden Backend", "hidden paragraph\n");
    let mut app = NoteApp::new_headless_hidden(&env.ctx, env.runtime(), true);
    assert!(app.tray.is_none());
    assert!(app.tray_error.is_none());
    assert!(app.hidden_start);
    assert!(app.window_hidden);
    assert!(
        app.hidden_start_gate.pending(),
        "hidden startup starts with one pending visibility enforcement"
    );
    // First tick must surface the window instead of staying invisible forever.
    app.tick(&env.ctx);
    assert!(!app.hidden_start);
    assert!(!app.hidden_start_gate.pending());
    assert!(!app.window_hidden, "tray unavailable -> window shown");
    // Rendering the fallback window must not emit a (late) Visible(false).
    let mut out = env
        .ctx
        .run_ui(frame_input(), |ui| app.render_ui(ui, &env.ctx));
    let visible = visible_commands(&out);
    out.textures_delta.clear();
    assert!(
        !visible.contains(&false),
        "tray unavailable fallback must not hide: {visible:?}"
    );
    assert!(
        app.status_message
            .as_deref()
            .unwrap_or("")
            .contains("--hidden"),
        "{:?}",
        app.status_message
    );
    assert!(app.pump_refresh(Duration::from_secs(20)));

    open_and_settle(&mut app, &path);
    edit_first_paragraph(&mut app, "dirty background edit");
    // Enable background residency at runtime while no tray exists.
    let mut next = app.runtime.settings().clone();
    next.background.tray_resident = true;
    app.runtime.update_settings(next).unwrap();
    assert!(app.runtime.is_background_required());
    assert!(app.tray.is_none());

    // Close request: background required but no tray -> must NOT hide; dirty
    // => cancel close and ask Save / Discard / Cancel in-app.
    app.on_close_requested(&env.ctx, true);
    assert!(
        !app.window_hidden,
        "background mode without tray must never hide into an unreachable process"
    );
    assert_eq!(app.pending_confirm, Some(PendingConfirm::Exit));
    assert!(!app.explicit_exit);
    assert!(app.session.is_some());
    assert_eq!(
        app.session.as_ref().unwrap().buffer.body(),
        "dirty background edit\n"
    );
    render(&mut app, &env.ctx, 2);
    // Runtime still alive while confirmation pending.
    let current = app.runtime.settings().clone();
    assert!(app.runtime.update_settings(current).is_ok());

    app.apply_confirm_choice(&env.ctx, ConfirmChoice::Discard);
    assert!(app.explicit_exit);
    assert!(app.pending_confirm.is_none());
    assert!(!app.window_hidden);
    assert!(
        app.runtime.run_patrol_now().is_err(),
        "exited after discard"
    );
    // Clean close without tray also exits rather than hiding (pure decision).
    assert_eq!(
        decide_close_request(false, true, false, false),
        CloseDecision::AllowClose
    );
}

// ---------------------------------------------------------------------------
// Hidden startup: enforce real OS visibility with a one-shot viewport command
// ---------------------------------------------------------------------------

#[test]
fn hidden_start_gate_sends_visible_false_once_and_tray_open_window_wins() {
    // Pure gate truth table.
    assert!(!HiddenStartGate::new(false).pending());
    let mut gate = HiddenStartGate::new(true);
    assert!(gate.pending());
    assert!(
        !gate.take_hide_command(false, true),
        "no tray -> never hide the only window"
    );
    assert!(
        !gate.pending(),
        "gate is consumed even when the tray is missing (no late hide)"
    );
    assert!(!gate.take_hide_command(true, true));
    let mut gate = HiddenStartGate::new(true);
    assert!(
        !gate.take_hide_command(true, false),
        "already-visible window must not be hidden"
    );
    let mut gate = HiddenStartGate::new(true);
    assert!(gate.take_hide_command(true, true));
    assert!(!gate.take_hide_command(true, true), "hide is one-shot");
    let mut gate = HiddenStartGate::new(true);
    gate.cancel();
    assert!(
        !gate.take_hide_command(true, true),
        "cancelled by show_window / explicit open"
    );

    // Headless egui frame: first frame with a tray available emits exactly one
    // ViewportCommand::Visible(false) in the root viewport output.
    let ctx = egui::Context::default();
    let mut gate = HiddenStartGate::new(true);
    let mut out = ctx.run_ui(frame_input(), |_ui| {
        assert!(enforce_hidden_start_visibility(&ctx, &mut gate, true, true));
    });
    assert_eq!(
        visible_commands(&out),
        vec![false],
        "first frame must send Visible(false) exactly once: {:?}",
        visible_commands(&out)
    );
    out.textures_delta.clear();

    // Later frames/tick must not re-hide (otherwise tray OpenWindow would be
    // undone on the next tick).
    let mut out = ctx.run_ui(frame_input(), |_ui| {
        assert!(!enforce_hidden_start_visibility(
            &ctx, &mut gate, true, true
        ));
    });
    assert!(
        visible_commands(&out).is_empty(),
        "later frames must not emit Visible(false) again: {:?}",
        visible_commands(&out)
    );
    out.textures_delta.clear();

    // Tray missing: no visibility command at all (fallback shows the window).
    let ctx = egui::Context::default();
    let mut gate = HiddenStartGate::new(true);
    let mut out = ctx.run_ui(frame_input(), |_ui| {
        assert!(!enforce_hidden_start_visibility(
            &ctx, &mut gate, false, true
        ));
    });
    assert!(
        visible_commands(&out).is_empty(),
        "tray missing -> no hide command: {:?}",
        visible_commands(&out)
    );
    out.textures_delta.clear();

    // Same-tick hide then tray OpenWindow: commands are ordered hide -> show,
    // so the backend ends visible; the gate must not fire again later.
    let ctx = egui::Context::default();
    let mut gate = HiddenStartGate::new(true);
    let mut out = ctx.run_ui(frame_input(), |_ui| {
        assert!(enforce_hidden_start_visibility(&ctx, &mut gate, true, true));
        // Same order as tick(): one-shot hide first, then polled tray action.
        gate.cancel();
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    });
    assert_eq!(
        visible_commands(&out),
        vec![false, true],
        "last visibility command must be Visible(true) after a same-tick OpenWindow: {:?}",
        visible_commands(&out)
    );
    out.textures_delta.clear();
    let mut out = ctx.run_ui(frame_input(), |_ui| {
        assert!(!enforce_hidden_start_visibility(
            &ctx, &mut gate, true, true
        ));
    });
    assert!(
        visible_commands(&out).is_empty(),
        "no re-hide after the window was opened: {:?}",
        visible_commands(&out)
    );
    out.textures_delta.clear();
}

#[test]
fn tray_open_window_cancels_pending_first_hide_and_no_later_frame_rehides() {
    let env = TestEnv::new();
    // (a) hidden startup with no tray: even a render before the first tick
    // must not emit Visible(false); the gate is consumed and tick shows window.
    let mut app = NoteApp::new_headless_hidden(&env.ctx, env.runtime(), true);
    assert!(app.hidden_start_gate.pending());
    let mut out = env
        .ctx
        .run_ui(frame_input(), |ui| app.render_ui(ui, &env.ctx));
    assert!(
        visible_commands(&out).is_empty(),
        "no tray -> render-only must never emit Visible(false): {:?}",
        visible_commands(&out)
    );
    out.textures_delta.clear();
    assert!(
        !app.hidden_start_gate.pending(),
        "gate is consumed even without a tray"
    );
    app.tick(&env.ctx);
    assert!(
        !app.window_hidden,
        "tray unavailable fallback shows the window"
    );
    assert!(!app.hidden_start);
    app.runtime.shutdown();
    drop(app);

    // (b) Tray "OpenWindow" arriving before any hide command was enforced:
    // show_window (what TrayAction::OpenWindow calls) cancels the pending hide
    // and sets the logical state visible; the next tick/frame must not hide.
    let mut app = NoteApp::new_headless_hidden(&env.ctx, env.runtime(), true);
    assert!(app.hidden_start_gate.pending());
    app.show_window(&env.ctx);
    assert!(!app.window_hidden);
    assert!(
        !app.hidden_start_gate.pending(),
        "opening from the tray cancels the pending first hide"
    );
    app.tick(&env.ctx);
    let mut out = env
        .ctx
        .run_ui(frame_input(), |ui| app.render_ui(ui, &env.ctx));
    let visible = visible_commands(&out);
    assert!(
        !visible.contains(&false),
        "no late Visible(false) after OpenWindow: {visible:?}"
    );
    assert!(!app.window_hidden, "window stays logically visible");
    out.textures_delta.clear();
    app.runtime.shutdown();
}

// ---------------------------------------------------------------------------
// Medium 9: background save failure must keep the draft
// ---------------------------------------------------------------------------

#[test]
fn background_save_failure_keeps_draft_and_old_effective_settings() {
    let env = TestEnv::new();
    let mut app = NoteApp::new_headless(&env.ctx, env.runtime_with(Arc::new(FailingAutostart)));
    assert!(app.pump_refresh(Duration::from_secs(20)));
    let old_background = app.runtime.settings().background.clone();
    assert!(!old_background.autostart);
    assert!(!old_background.tray_resident);
    assert!(!old_background.patrol.enabled);

    app.background_form.tray_resident = true;
    app.background_form.autostart = true;
    app.background_form.patrol_enabled = true;
    app.background_form.schedule_mode = ScheduleMode::Interval;
    app.background_form.interval_minutes = 45;
    app.background_form.include_titles_in_notifications = true;
    app.apply_background_settings();

    let err = app.settings_error.clone().expect("save failure is shown");
    assert!(!err.is_empty());
    assert!(app.settings_ok.is_none());
    assert!(
        app.status_message
            .as_deref()
            .unwrap_or("")
            .contains("草稿已保留"),
        "{:?}",
        app.status_message
    );
    assert_eq!(
        app.runtime.settings().background,
        old_background,
        "runtime keeps old effective settings on failure"
    );
    assert!(app.background_form.tray_resident, "draft kept");
    assert!(app.background_form.autostart, "draft kept");
    assert!(app.background_form.patrol_enabled, "draft kept");
    assert_eq!(app.background_form.schedule_mode, ScheduleMode::Interval);
    assert_eq!(app.background_form.interval_minutes, 45);
    assert!(app.background_form.include_titles_in_notifications);
    // Settings page still renders the failed draft + effective summary.
    app.view = note_desktop::app::View::Settings;
    render(&mut app, &env.ctx, 2);
    assert_eq!(app.background_form.interval_minutes, 45);

    // Form validation failure also preserves the exact user draft.
    app.background_form.interval_minutes = 0;
    let draft_before = app.background_form.clone();
    app.apply_background_settings();
    assert!(app.settings_error.is_some());
    assert_eq!(
        app.background_form, draft_before,
        "invalid draft preserved too"
    );
    assert_eq!(app.runtime.settings().background, old_background);
    app.runtime.shutdown();
}

// ---------------------------------------------------------------------------
// Medium 8: background refresh worker + generation/vault/target guards
// ---------------------------------------------------------------------------

#[test]
fn async_refresh_latest_generation_wins_and_save_updates_session_before_worker() {
    let env = TestEnv::new();
    let (ownership_id, ownership_path) =
        env.create("Rust Ownership", "ownership rules and borrowing\n");
    let (_beta_id, _beta_path) = env.create("Beta Note", "beta exclusive content\n");
    let (target_id, target_path) = env.create("Backlink Target", "target paragraph\n");
    let (source_id, source_path) =
        env.create("Backlink Source", "See [[Backlink Target]] for details.\n");

    let mut app = NoteApp::new_headless(&env.ctx, env.runtime());
    assert!(
        app.refresh_worker.is_some(),
        "worker thread must be active, not the synchronous fallback"
    );
    assert!(
        app.is_refreshing(),
        "construction only submits the refresh; it does not block the UI thread"
    );
    assert!(app.pump_refresh(Duration::from_secs(20)));
    assert!(!app.is_refreshing());
    assert_eq!(app.all_items.len(), 4);
    assert!(app.review.report.is_some());
    assert!(app.link_graph.is_some());

    // Rapid search changes: results are produced by the worker and only the
    // latest generation is applied.
    app.query.review_mode = true;
    app.query.trust = TrustFilter::All;
    app.query.text = "ownership".into();
    app.refresh_list();
    assert!(
        app.is_refreshing(),
        "text search is submitted to the worker"
    );
    app.query.text = "beta".into();
    app.refresh_list();
    app.query.text = "ownership".into();
    app.refresh_list();
    assert!(app.pump_refresh(Duration::from_secs(20)));
    assert!(app.list_page.error.is_none(), "{:?}", app.list_page.error);
    assert_eq!(app.list_page.items.len(), 1);
    assert_eq!(app.list_page.items[0].title, "Rust Ownership");

    // Empty search text filters the cached list locally (no worker wait).
    app.query.text.clear();
    app.refresh_list();
    assert!(!app.is_refreshing(), "empty query is a pure local filter");
    assert_eq!(app.list_page.items.len(), 4);

    // Saving updates the current session synchronously, then lists/review/graph
    // are refreshed asynchronously in the worker.
    open_and_settle(&mut app, &ownership_path);
    edit_first_paragraph(&mut app, "saved async body");
    assert!(app.save_body_and_metadata());
    assert!(
        !app.session.as_ref().unwrap().buffer.is_dirty(),
        "session is current immediately after a successful save"
    );
    assert_eq!(
        app.session.as_ref().unwrap().buffer.body(),
        "saved async body\n"
    );
    assert_eq!(
        env.service.read_by_id(&ownership_id).unwrap().body,
        "saved async body\n"
    );
    assert!(
        app.is_refreshing(),
        "list/review/graph/backlinks refresh after save is queued asynchronously"
    );
    assert!(app.pump_refresh(Duration::from_secs(20)));
    assert!(!app.is_refreshing());

    // Backlinks target race: request for target, immediately switch to source.
    // Only the latest generation may be applied and backlinks must never attach
    // to the wrong note.
    assert!(app.open_note_by_path(&target_path, None));
    // No pump between these two opens: two base requests are in flight/queued.
    assert!(app.open_note_by_path(&source_path, None));
    assert!(app.pump_refresh(Duration::from_secs(20)));
    assert_eq!(app.session.as_ref().unwrap().path, source_path);
    // Backlinks for the newly selected source (which has no inbound links);
    // none yet is also acceptable, stale target backlinks are not.
    if let Some(backlinks) = &app.backlinks {
        assert_eq!(backlinks.target_id, source_id);
        assert_eq!(backlinks.target_path, source_path);
        assert!(backlinks.backlinks.is_empty(), "{:?}", backlinks.backlinks);
    }
    assert_ne!(
        app.backlinks.as_ref().map(|b| b.target_id.as_str()),
        Some(target_id.as_str()),
        "stale backlinks from the previously open target must never be shown"
    );
    assert!(
        app.outbound.iter().any(|link| {
            link.resolved && link.target_path.as_deref() == Some(target_path.as_str())
        }),
        "outbound links follow the newly selected note: {:?}",
        app.outbound
    );

    open_and_settle(&mut app, &target_path);
    let backlinks = app.backlinks.as_ref().expect("target backlinks computed");
    assert_eq!(backlinks.target_id, target_id);
    assert_eq!(backlinks.target_path, target_path);
    assert!(
        backlinks
            .backlinks
            .iter()
            .any(|link| link.source_path == source_path),
        "inbound link from source is shown for target: {:?}",
        backlinks.backlinks
    );
    app.runtime.shutdown();
}

// ---------------------------------------------------------------------------
// Non-blocking manual patrol request (runtime scheduler thread)
// ---------------------------------------------------------------------------

#[test]
fn manual_patrol_request_returns_immediately_and_completes_via_poll_events() {
    let env = TestEnv::new();
    let _due = env
        .service
        .create(
            CreateInput {
                title: "Patrol Due Note".into(),
                body: "review due fixture body\n".into(),
                verified: true,
                review_after: Some(chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap()),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let mut app = env.app();
    assert!(app.runtime.recent_patrol().is_none());
    assert!(!app.patrol_in_flight());

    // Scheduled patrol stays off; in-app/system notifications off for the first
    // request so the completion status is not immediately replaced by a
    // NotificationAdded status line.
    let mut candidate = app.runtime.settings().clone();
    assert!(
        !candidate.background.patrol.enabled,
        "scheduled patrol default is off"
    );
    candidate.background.in_app_notifications = false;
    candidate.background.system_notifications = false;
    app.runtime.update_settings(candidate).unwrap();

    // 1) Request returns immediately: runtime mirrors only refresh in poll_events.
    app.request_patrol_now();
    assert!(app.patrol_error.is_none(), "{:?}", app.patrol_error);
    assert!(app.patrol_in_flight());
    assert!(
        app.status_message
            .as_deref()
            .unwrap_or("")
            .contains("已提交"),
        "{:?}",
        app.status_message
    );
    assert!(
        app.runtime.recent_patrol().is_none(),
        "request itself must not wait for / refresh the recent_patrol mirror"
    );
    assert!(app.runtime.notifications().is_empty());
    // The in-flight hint renders in both views without running the patrol.
    app.view = note_desktop::app::View::Notifications;
    render(&mut app, &env.ctx, 1);
    app.view = note_desktop::app::View::Settings;
    render(&mut app, &env.ctx, 1);
    assert!(
        app.patrol_in_flight(),
        "render_ui must not execute the patrol on the UI thread"
    );

    // 2) Completion is observed through poll_events (driven by tick()).
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while app.patrol_in_flight() && std::time::Instant::now() < deadline {
        app.tick(&env.ctx);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        !app.patrol_in_flight(),
        "PatrolCompleted event must clear the in-flight hint"
    );
    let first_run = app
        .runtime
        .recent_patrol()
        .cloned()
        .expect("recent_patrol mirror is updated via poll_events");
    assert!(!first_run.summary.is_empty(), "{first_run:?}");
    assert!(app.patrol_error.is_none(), "{:?}", app.patrol_error);
    assert!(
        app.status_message
            .as_deref()
            .unwrap_or("")
            .contains("后台巡检完成"),
        "{:?}",
        app.status_message
    );
    assert!(
        app.runtime.notifications().is_empty(),
        "in_app_notifications=false produced no notifications"
    );

    // 3) With in-app notifications enabled, another request (still with
    // scheduled patrol disabled) produces notification events via poll_events.
    // Add a new due note first: notification de-duplication keys were already
    // recorded for the first batch even though in-app notifications were off.
    let _due_two = env
        .service
        .create(
            CreateInput {
                title: "Patrol Due Note Two".into(),
                body: "second review due fixture body\n".into(),
                verified: true,
                review_after: Some(chrono::NaiveDate::from_ymd_opt(2020, 1, 2).unwrap()),
                ..CreateInput::default()
            },
            Actor::Human,
        )
        .unwrap();
    let mut candidate = app.runtime.settings().clone();
    candidate.background.in_app_notifications = true;
    app.runtime.update_settings(candidate).unwrap();
    app.request_patrol_now();
    assert!(app.patrol_in_flight());
    assert_eq!(
        app.runtime.recent_patrol().map(|run| run.summary.clone()),
        Some(first_run.summary.clone()),
        "request does not synchronously replace the recent_patrol mirror"
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while app.patrol_in_flight() && std::time::Instant::now() < deadline {
        app.tick(&env.ctx);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!app.patrol_in_flight());
    assert!(app.patrol_error.is_none(), "{:?}", app.patrol_error);
    assert!(
        !app.runtime.notifications().is_empty(),
        "manual patrol with scheduled patrol disabled still produced in-app notifications"
    );
    app.view = note_desktop::app::View::Notifications;
    render(&mut app, &env.ctx, 2);

    // 4) After shutdown the request is rejected through the existing error path.
    app.runtime.shutdown();
    app.request_patrol_now();
    assert!(!app.patrol_in_flight());
    let err = app
        .patrol_error
        .clone()
        .expect("shutdown rejection is surfaced");
    assert!(err.contains("立即运行巡检失败"), "{err}");
    assert!(
        app.status_message
            .as_deref()
            .unwrap_or("")
            .contains("立即运行巡检失败")
    );
}

// ---------------------------------------------------------------------------
// Medium 7: same-revision derived refresh at app level (draft preserved)
// ---------------------------------------------------------------------------

#[test]
fn same_revision_rollover_updates_session_derived_state_without_touching_app_draft() {
    let env = TestEnv::new();
    let (_id, path) = env.create("App Rollover", "rollover paragraph\n");
    let mut app = env.app();
    open_and_settle(&mut app, &path);
    app.metadata_form.as_mut().unwrap().summary = "app metadata draft".into();
    edit_first_paragraph(&mut app, "app dirty body");
    let mut read = env.service.read_by_path(&path).unwrap();
    let later = read.today + chrono::Duration::days(400);
    read.today = later;
    read.freshness = note_core::model::FreshnessStatus::Expired;
    read.inactive_reason = Some(note_core::model::InactiveReason::Archived);
    read.trust.effective = note_core::model::TrustState::Untrusted;
    read.trust.invalid_reason = Some(note_core::model::TrustInvalidReason::BodyChanged);
    read.warnings = vec!["synthetic rollover warning".into()];
    app.session
        .as_mut()
        .unwrap()
        .apply_same_revision_read(&read);
    let session = app.session.as_ref().unwrap();
    assert_eq!(session.today, later);
    assert_eq!(
        session.freshness,
        note_core::model::FreshnessStatus::Expired
    );
    assert_eq!(
        session.inactive_reason,
        Some(note_core::model::InactiveReason::Archived)
    );
    assert_eq!(session.warnings, read.warnings);
    assert!(session.buffer.is_dirty());
    assert_eq!(session.buffer.body(), "app dirty body\n");
    // The app-held metadata draft is untouched by the derived refresh.
    assert_eq!(
        app.metadata_form.as_ref().unwrap().summary.as_str(),
        "app metadata draft"
    );
    assert!(app.any_dirty());
    app.runtime.shutdown();
}
