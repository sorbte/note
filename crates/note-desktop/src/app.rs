//! Application state, runtime integration, conflict/refresh orchestration and
//! the eframe `App` implementation for `note-desktop`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use note_core::config::McpWriteMode;
use note_core::links::{LinkGraph, ResolvedLink};
use note_core::model::{Actor, CreateInput, NoteKind};
use note_core::service::{BacklinksResult, NoteService};
use note_runtime::DesktopRuntime;
use note_runtime::RuntimeEvent;
use note_runtime::http_host::HttpRuntimeStatus;
use note_runtime::settings::{DesktopSettings, NavigationTarget};
use ulid::Ulid;

use crate::browse::{ListPage, ListQuery, NoteListItem, ReviewFilter, ReviewItem, ReviewResult};
use crate::editor::EditorMode;
use crate::graph::{GraphFilter, GraphViewData, build_graph_view};
use crate::metadata_form::{MetadataForm, VerifyForm, split_tags_input};
use crate::refresh::{
    self, BacklinksTarget, BaseRequest, BaseResult, ListRequest, ListResult, PollOutcome,
    RefreshWorker, WorkerResult,
};
use crate::runtime_glue::{
    BackgroundForm, HttpForm, apply_background_form, apply_http_form, export_note_html_to_vault,
    http_status_text, nav_target_label, patrol_status_text, review_filter_for_nav,
    stdio_mode_label, try_update_settings,
};
use crate::session::{
    ConflictChoice, ConflictResolution, DeleteOutcome, ExternalSyncOutcome, MoveOutcome,
    NoteSession, SaveOutcome, fallback_title_from_path, format_core_error,
};
use crate::tray::{TrayAction, TrayHost};
use crate::ui_widgets::InlineClick;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Notes,
    Review,
    Graph,
    Notifications,
    Settings,
}

impl View {
    pub const ALL: [View; 5] = [
        View::Notes,
        View::Review,
        View::Graph,
        View::Notifications,
        View::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            View::Notes => "笔记",
            View::Review => "待处理 / 评审",
            View::Graph => "链接图谱",
            View::Notifications => "通知中心",
            View::Settings => "设置",
        }
    }
}

#[derive(Debug, Clone)]
pub struct NewNoteForm {
    pub title: String,
    pub path: String,
    pub body: String,
    pub tags: String,
    pub kind: NoteKind,
    pub idempotency_key: String,
}

impl Default for NewNoteForm {
    fn default() -> Self {
        Self::fresh()
    }
}

impl NewNoteForm {
    pub fn fresh() -> Self {
        Self {
            title: String::new(),
            path: String::new(),
            body: String::new(),
            tags: String::new(),
            kind: NoteKind::Knowledge,
            idempotency_key: Ulid::generate().to_string(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MoveReportView {
    pub old_path: String,
    pub new_path: String,
    pub updated: Vec<String>,
    pub failed: Vec<(String, String, String)>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct MoveUiState {
    pub new_path: String,
    pub update_backlinks: bool,
    pub report: Option<MoveReportView>,
    pub error: Option<String>,
}

/// In-app confirmation dialog for a destructive/terminal action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingConfirm {
    /// Save / discard / cancel before fully exiting (window close, top-bar exit,
    /// tray exit when the window would otherwise be destroyed).
    Exit,
    /// Save / discard / cancel before reloading the note from disk.
    Reload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmChoice {
    Save,
    Discard,
    Cancel,
}

/// What a window-close request must do (pure decision, unit-tested).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseDecision {
    /// Close now; caller shuts the runtime down.
    AllowClose,
    /// Hide to tray and keep the buffer (background capabilities + tray OK).
    HideToTray,
    /// Cancel the close and ask Save / Discard / Cancel in-app.
    ConfirmExit,
}

/// Decide what a close request means. The window is only hidden when a tray
/// exists as a way back; without a tray, background mode must not turn the app
/// into an unreachable hidden process.
pub fn decide_close_request(
    explicit_exit: bool,
    background_required: bool,
    tray_available: bool,
    has_local_changes: bool,
) -> CloseDecision {
    if explicit_exit {
        CloseDecision::AllowClose
    } else if background_required && tray_available {
        CloseDecision::HideToTray
    } else if has_local_changes {
        CloseDecision::ConfirmExit
    } else {
        CloseDecision::AllowClose
    }
}

/// What an explicit exit request (top bar / tray) must do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitRequest {
    ExitNow,
    ConfirmExit,
}

pub fn decide_exit_request(has_local_changes: bool) -> ExitRequest {
    if has_local_changes {
        ExitRequest::ConfirmExit
    } else {
        ExitRequest::ExitNow
    }
}

/// One-shot gate for enforcing `--hidden` at the OS viewport level.
///
/// `.with_visible(false)` on `ViewportBuilder` is only a hint (on the Windows
/// eframe backend the top-level window has still been observed to appear), so
/// the app additionally sends `ViewportCommand::Visible(false)` once on the
/// first tick/render of a hidden start — but only when a tray actually exists
/// (so the window can be reopened) and the window is still supposed to be
/// hidden. The gate is consumed on first use and cancelled when `show_window`
/// runs, so a tray "打开窗口" is never overridden by a late hide command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HiddenStartGate {
    pending: bool,
}

impl HiddenStartGate {
    pub fn new(hidden: bool) -> Self {
        Self { pending: hidden }
    }

    pub fn pending(&self) -> bool {
        self.pending
    }

    /// Cancel the pending one-shot (the window was explicitly opened, the
    /// startup is no longer hidden-only, or the app is exiting).
    pub fn cancel(&mut self) {
        self.pending = false;
    }

    /// Consume the pending one-shot. Returns true when the caller must send
    /// `ViewportCommand::Visible(false)` now. Tray unavailable or a window that
    /// is already logically visible must never be hidden.
    pub fn take_hide_command(&mut self, tray_available: bool, window_hidden: bool) -> bool {
        if !self.pending {
            return false;
        }
        self.pending = false;
        tray_available && window_hidden
    }
}

/// Shared one-shot hidden-start visibility enforcement. Used by
/// `NoteApp::{tick, render_ui}` and exercised directly by headless tests that
/// inspect `FullOutput::viewport_output` commands. Returns true when a
/// `ViewportCommand::Visible(false)` was sent.
pub fn enforce_hidden_start_visibility(
    ctx: &egui::Context,
    gate: &mut HiddenStartGate,
    tray_available: bool,
    window_hidden: bool,
) -> bool {
    if gate.take_hide_command(tray_available, window_hidden) {
        // Idempotent, sent at most once per hidden start (not every tick).
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        true
    } else {
        false
    }
}

/// Per-delete-intent idempotency state. The key is minted when the confirmation
/// UI is armed and reused for every retry (including after a failure or conflict)
/// until the delete succeeds or the user explicitly cancels / closes the note.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeleteIntent {
    pub armed: bool,
    pub key: Option<String>,
}

impl DeleteIntent {
    pub fn is_armed(&self) -> bool {
        self.armed
    }

    /// Enter the confirmation state. An existing key (from a failed attempt) is
    /// kept so retries are idempotent.
    pub fn arm(&mut self, new_key: impl FnOnce() -> String) {
        self.armed = true;
        if self.key.is_none() {
            self.key = Some(new_key());
        }
    }

    /// Key to use for one delete attempt; `None` when not armed.
    pub fn key_for_attempt(&mut self, new_key: impl FnOnce() -> String) -> Option<String> {
        if !self.armed {
            return None;
        }
        if self.key.is_none() {
            self.key = Some(new_key());
        }
        self.key.clone()
    }

    /// A revision conflict rejected the delete; leave confirmation state but
    /// keep the SAME key so re-arming before retry reuses it.
    pub fn on_conflict(&mut self) {
        self.armed = false;
    }

    /// A failed attempt keeps both the confirmation and the key for retry.
    pub fn on_failure(&mut self) {
        self.armed = true;
    }

    pub fn on_success(&mut self) {
        self.armed = false;
        self.key = None;
    }

    /// Explicit cancel / leaving the note: forget the intent and its key.
    pub fn clear(&mut self) {
        self.armed = false;
        self.key = None;
    }
}

pub struct NoteApp {
    pub runtime: DesktopRuntime,
    pub vault_root: PathBuf,
    pub view: View,
    pub session: Option<NoteSession>,
    pub default_editor_mode: EditorMode,
    pub metadata_form: Option<MetadataForm>,
    pub metadata_error: Option<String>,
    pub verify_form: VerifyForm,
    pub verify_error: Option<String>,
    pub trust_basis: String,
    pub trust_error: Option<String>,
    pub editing_block: Option<usize>,
    pub conflict_show_diff: bool,
    pub conflict_error: Option<String>,
    pub delete_intent: DeleteIntent,
    pub delete_error: Option<String>,
    pub pending_confirm: Option<PendingConfirm>,
    pub pending_confirm_error: Option<String>,
    pub move_ui: MoveUiState,
    pub export_result: Option<Result<PathBuf, String>>,
    pub highlight_block: Option<String>,

    // Note list / filters
    pub query: ListQuery,
    pub list_page: ListPage,
    pub all_items: Vec<NoteListItem>,
    pub all_error: Option<String>,
    pub all_warnings: Vec<String>,
    pub tags_by_path: HashMap<String, Vec<String>>,
    pub tag_filter_text: String,

    // Review view
    pub review: ReviewResult,
    pub review_filter: ReviewFilter,

    // Graph / backlinks
    pub link_graph: Option<LinkGraph>,
    pub graph_filter: GraphFilter,
    pub graph_data: GraphViewData,
    pub graph_error: Option<String>,
    pub backlinks: Option<BacklinksResult>,
    pub backlinks_error: Option<String>,
    pub outbound: Vec<ResolvedLink>,

    // Notifications
    pub notif_message: Option<String>,

    // Settings
    pub http_form: HttpForm,
    pub background_form: BackgroundForm,
    pub settings_error: Option<String>,
    pub settings_ok: Option<String>,
    pub stdio_enabled: bool,
    pub stdio_mode: McpWriteMode,
    pub stdio_error: Option<String>,
    pub stdio_ok: Option<String>,
    pub http_status: HttpRuntimeStatus,
    pub patrol_error: Option<String>,
    /// When an immediate patrol request was submitted to the runtime scheduler
    /// thread and no completion/error event has been polled yet. The indicator
    /// is best-effort UI state (a 120s stale guard only affects the badge).
    pub patrol_requested_at: Option<Instant>,

    // Dialogs
    pub new_note_open: bool,
    pub new_note_form: NewNoteForm,
    pub new_note_error: Option<String>,

    // Status / tray / lifecycle
    pub status_message: Option<String>,
    pub error_log: Vec<String>,
    pub tray: Option<TrayHost>,
    pub tray_error: Option<String>,
    pub hidden_start: bool,
    pub window_hidden: bool,
    pub hidden_start_gate: HiddenStartGate,
    pub explicit_exit: bool,
    pub last_external_check: Instant,
    pub last_tray_update: Instant,
    pub last_hover_help: bool,

    // Background refresh (worker thread). The UI thread only submits requests
    // and polls results; generation + vault checks reject stale results.
    pub refresh_worker: Option<RefreshWorker>,
    pub refresh_error: Option<String>,
    pub base_generation: u64,
    pub applied_base_generation: u64,
    pub list_generation: u64,
    pub applied_list_generation: u64,
}

impl NoteApp {
    pub fn new(cc: &eframe::CreationContext<'_>, runtime: DesktopRuntime, hidden: bool) -> Self {
        Self::new_with_context(&cc.egui_ctx, runtime, hidden)
    }

    /// Construct the app with an explicit egui context (used by `new` and by
    /// headless `Context::run_ui` tests that never open a window).
    pub fn new_with_context(ctx: &egui::Context, runtime: DesktopRuntime, hidden: bool) -> Self {
        Self::build(ctx, runtime, hidden, true)
    }

    /// Headless constructor for tests: never creates a real tray icon and
    /// starts hidden=false. All other state and the real runtime are used.
    pub fn new_headless(ctx: &egui::Context, runtime: DesktopRuntime) -> Self {
        Self::build(ctx, runtime, false, false)
    }

    /// Headless constructor that can simulate a hidden startup without a tray
    /// (used to verify the "tray unavailable -> show window" fallback).
    pub fn new_headless_hidden(ctx: &egui::Context, runtime: DesktopRuntime, hidden: bool) -> Self {
        Self::build(ctx, runtime, hidden, false)
    }

    fn build(
        ctx: &egui::Context,
        runtime: DesktopRuntime,
        hidden: bool,
        create_tray: bool,
    ) -> Self {
        ctx.set_visuals(egui::Visuals::light());
        let vault_root = runtime.note().vault_root.clone();
        let settings = runtime.settings().clone();
        let stdio = runtime.note().config.mcp.stdio.clone();
        let http_form = HttpForm::from_settings(&settings.http);
        let background_form = BackgroundForm::from_settings(&settings.background);
        let graph_filter = GraphFilter::from_settings(
            &settings.ui.graph_layout,
            settings.ui.graph_show_isolated,
            settings.ui.graph_show_broken,
            &settings.ui.graph_tag_filter,
            false,
        );
        let tag_filter_text = settings.ui.graph_tag_filter.clone();
        let default_editor_mode = EditorMode::from_setting(&settings.ui.editor_mode_default);
        let (tray, tray_error) = if create_tray {
            match TrayHost::create() {
                Ok(tray) => (Some(tray), None),
                Err(err) => (None, Some(err)),
            }
        } else {
            (None, None)
        };
        let (refresh_worker, mut refresh_error) = {
            let wake_ctx = ctx.clone();
            let wake = Arc::new(move || wake_ctx.request_repaint());
            match RefreshWorker::spawn(runtime.note().clone(), Some(wake)) {
                Ok(worker) => (Some(worker), None),
                Err(err) => (
                    None,
                    Some(format!("{err}（已退化为同步刷新；界面功能不受影响）")),
                ),
            }
        };
        let mut app = Self {
            runtime,
            vault_root,
            view: View::Notes,
            session: None,
            default_editor_mode,
            metadata_form: None,
            metadata_error: None,
            verify_form: VerifyForm::default(),
            verify_error: None,
            trust_basis: String::new(),
            trust_error: None,
            editing_block: None,
            conflict_show_diff: false,
            conflict_error: None,
            delete_intent: DeleteIntent::default(),
            delete_error: None,
            pending_confirm: None,
            pending_confirm_error: None,
            move_ui: MoveUiState::default(),
            export_result: None,
            highlight_block: None,
            query: ListQuery::default(),
            list_page: ListPage::default(),
            all_items: Vec::new(),
            all_error: None,
            all_warnings: Vec::new(),
            tags_by_path: HashMap::new(),
            tag_filter_text,
            review: ReviewResult::default(),
            review_filter: ReviewFilter::All,
            link_graph: None,
            graph_filter,
            graph_data: GraphViewData::default(),
            graph_error: None,
            backlinks: None,
            backlinks_error: None,
            outbound: Vec::new(),
            notif_message: None,
            http_form,
            background_form,
            settings_error: None,
            settings_ok: None,
            stdio_enabled: stdio.enabled,
            stdio_mode: stdio.mode,
            stdio_error: None,
            stdio_ok: None,
            http_status: HttpRuntimeStatus::stopped(),
            patrol_error: None,
            patrol_requested_at: None,
            new_note_open: false,
            new_note_form: NewNoteForm::fresh(),
            new_note_error: None,
            status_message: None,
            error_log: Vec::new(),
            tray,
            tray_error,
            hidden_start: hidden,
            window_hidden: hidden,
            hidden_start_gate: HiddenStartGate::new(hidden),
            explicit_exit: false,
            last_external_check: Instant::now(),
            last_tray_update: Instant::now(),
            last_hover_help: false,
            refresh_worker,
            refresh_error: refresh_error.take(),
            base_generation: 0,
            applied_base_generation: 0,
            list_generation: 0,
            applied_list_generation: 0,
        };
        app.http_status = app.runtime.http_status();
        if let Some(err) = &app.tray_error {
            app.push_error(format!(
                "系统托盘不可用：{err}（应用仍可正常使用；后台驻留时关窗不会隐藏到无入口的后台，改为退出确认/直接退出；--hidden 时会直接显示窗口）"
            ));
        }
        if let Some(err) = app.refresh_error.clone() {
            app.push_error(err);
        }
        app.poll_runtime_and_tray(ctx);
        app.request_base_refresh();
        app.refresh_tray_status();
        app
    }

    pub fn note(&self) -> NoteService {
        self.runtime.note().clone()
    }

    pub fn push_error(&mut self, message: String) {
        self.status_message = Some(message.clone());
        self.error_log.push(message);
        if self.error_log.len() > 40 {
            self.error_log.remove(0);
        }
    }

    pub fn set_status(&mut self, message: impl Into<String>) {
        self.status_message = Some(message.into());
    }

    /// True when the open note has unsaved body or metadata changes.
    pub fn any_dirty(&self) -> bool {
        let Some(session) = &self.session else {
            return false;
        };
        if session.buffer.is_dirty() {
            return true;
        }
        if let (Some(meta), Some(form)) = (&session.metadata, &self.metadata_form)
            && form.is_dirty(meta)
        {
            return true;
        }
        false
    }

    // ---------------------------------------------------------------------
    // Data refresh
    // ---------------------------------------------------------------------

    /// True while a background base/list refresh has been submitted but not yet
    /// applied (or was superseded by a newer generation).
    pub fn is_refreshing(&self) -> bool {
        self.applied_base_generation < self.base_generation
            || self.applied_list_generation < self.list_generation
    }

    pub fn current_backlinks_target(&self) -> Option<BacklinksTarget> {
        self.session.as_ref().map(|session| BacklinksTarget {
            note_id: session.note_id.clone(),
            path: session.path.clone(),
        })
    }

    fn current_base_request(&self, reindex: bool) -> BaseRequest {
        BaseRequest {
            generation: self.base_generation,
            vault_root: self.vault_root.clone(),
            backlinks_target: self.current_backlinks_target(),
            reindex,
        }
    }

    fn degrade_refresh_worker(&mut self, err: &str) {
        if self.refresh_worker.take().is_some() {
            let message = format!("后台刷新线程不可用：{err}；已退化为同步刷新");
            self.refresh_error = Some(message.clone());
            self.push_error(message);
        }
    }

    /// Request a full background refresh (all notes, review/doctor, graph,
    /// backlinks) plus a follow-up list refresh. Never scans the vault on the UI
    /// thread unless spawning the worker thread failed (documented fallback).
    pub fn request_base_refresh(&mut self) {
        self.base_generation = self.base_generation.saturating_add(1);
        let request = self.current_base_request(false);
        let sent = self
            .refresh_worker
            .as_ref()
            .map(|worker| worker.submit_base(request.clone()));
        match sent {
            Some(Ok(())) => {}
            Some(Err(err)) => {
                self.degrade_refresh_worker(&err);
                let result = refresh::run_base_job(&self.note(), &request);
                self.apply_base_result(result);
            }
            None => {
                let result = refresh::run_base_job(&self.note(), &request);
                self.apply_base_result(result);
            }
        }
    }

    /// Run `note.reindex()` (derived cache only) and a full refresh in the
    /// background worker.
    pub fn request_reindex_refresh(&mut self) {
        self.base_generation = self.base_generation.saturating_add(1);
        let request = self.current_base_request(true);
        let sent = self
            .refresh_worker
            .as_ref()
            .map(|worker| worker.submit_base(request.clone()));
        match sent {
            Some(Ok(())) => {}
            Some(Err(err)) => {
                self.degrade_refresh_worker(&err);
                let result = refresh::run_base_job(&self.note(), &request);
                self.apply_base_result(result);
            }
            None => {
                let result = refresh::run_base_job(&self.note(), &request);
                self.apply_base_result(result);
            }
        }
    }

    /// Backwards-compatible name: now submits an asynchronous worker request.
    pub fn refresh_all(&mut self) {
        self.request_base_refresh();
    }

    fn apply_local_list(&mut self) {
        self.list_page = refresh::build_local_list(
            &self.all_items,
            self.all_error.as_deref(),
            &self.all_warnings,
            &self.query,
        );
    }

    /// Re-run the list query. Empty search text filters/sorts the cached item
    /// list locally (pure, no I/O); full-text search runs in the worker.
    pub fn request_list_refresh(&mut self) {
        self.list_generation = self.list_generation.saturating_add(1);
        if self.query.text.trim().is_empty() {
            // Empty query is local: cancel any in-flight worker list result by
            // treating this generation as already applied.
            self.applied_list_generation = self.list_generation;
            self.apply_local_list();
            return;
        }
        let request = ListRequest {
            generation: self.list_generation,
            vault_root: self.vault_root.clone(),
            query: self.query.clone(),
        };
        let sent = self
            .refresh_worker
            .as_ref()
            .map(|worker| worker.submit_list(request.clone()));
        match sent {
            Some(Ok(())) => {}
            Some(Err(err)) => {
                self.degrade_refresh_worker(&err);
                let result = refresh::run_list_job(&self.note(), &request);
                self.apply_list_result(result);
            }
            None => {
                let result = refresh::run_list_job(&self.note(), &request);
                self.apply_list_result(result);
            }
        }
    }

    pub fn refresh_list(&mut self) {
        self.request_list_refresh();
    }

    /// Re-run review/doctor (and graph/list) asynchronously in the worker.
    pub fn refresh_review(&mut self) {
        self.request_base_refresh();
    }

    pub fn refresh_graph(&mut self) {
        let Some(graph) = &self.link_graph else {
            self.graph_data = GraphViewData::default();
            return;
        };
        let focus = self.session.as_ref().map(|s| s.path.clone());
        self.graph_data = build_graph_view(
            graph,
            &self.tags_by_path,
            &self.graph_filter,
            focus.as_deref(),
        );
    }

    /// Recompute outbound links for the open note from the cached graph.
    pub fn sync_outbound_from_graph(&mut self) {
        let Some(session) = &self.session else {
            self.outbound.clear();
            return;
        };
        let path = session.path.clone();
        self.outbound = self
            .link_graph
            .as_ref()
            .map(|graph| {
                graph
                    .links
                    .iter()
                    .filter(|link| link.source_path == path)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
    }

    /// Clear stale backlinks, recompute outbound links locally, and request
    /// fresh backlinks (computed by the worker for the current note target).
    pub fn refresh_backlinks(&mut self) {
        self.backlinks = None;
        self.backlinks_error = None;
        self.sync_outbound_from_graph();
        self.request_base_refresh();
    }

    fn apply_base_result(&mut self, result: BaseResult) {
        if !refresh::base_result_is_current(
            result.generation,
            self.base_generation,
            &result.vault_root,
            &self.vault_root,
        ) {
            return;
        }
        self.applied_base_generation = result.generation;
        self.all_error = result.all_error;
        self.all_warnings = result.all_warnings;
        self.all_items = if self.all_error.is_some() {
            Vec::new()
        } else {
            result.all_items
        };
        self.tags_by_path = self
            .all_items
            .iter()
            .map(|item| (item.path.clone(), item.tags.clone()))
            .collect();
        self.review = result.review;
        self.link_graph = self.review.graph.clone();
        let current_target = self.current_backlinks_target();
        if result.backlinks_target == current_target {
            self.backlinks = result.backlinks;
            self.backlinks_error = result.backlinks_error;
        } else {
            // The open note changed while this job ran: never attach these
            // backlinks to the wrong note; ask the worker again for the new one.
            self.backlinks = None;
            self.backlinks_error = None;
            self.request_base_refresh();
        }
        self.sync_outbound_from_graph();
        self.refresh_graph();
        if let Some(message) = result.reindex_message {
            match message {
                Ok(ok) => self.set_status(ok),
                Err(err) => self.push_error(err),
            }
        }
        if self.query.text.trim().is_empty() {
            self.list_generation = self.list_generation.saturating_add(1);
            self.applied_list_generation = self.list_generation;
            self.apply_local_list();
        } else {
            // Re-run search against the refreshed index/graph.
            self.request_list_refresh();
        }
    }

    fn apply_list_result(&mut self, result: ListResult) {
        if !refresh::list_result_is_current(
            result.generation,
            self.list_generation,
            &result.vault_root,
            &self.vault_root,
        ) {
            return;
        }
        self.applied_list_generation = result.generation;
        self.list_page = result.page;
    }

    /// Drain worker results without blocking. Returns true when any result was
    /// applied. If the worker thread died, pending work is finished synchronously
    /// once (degraded fallback) so the UI never hangs in "refreshing".
    pub fn poll_refresh_results(&mut self) -> bool {
        let mut results: Vec<WorkerResult> = Vec::new();
        let mut disconnected = false;
        if let Some(worker) = &self.refresh_worker {
            loop {
                match worker.poll() {
                    PollOutcome::Result(result) => results.push(result),
                    PollOutcome::Empty => break,
                    PollOutcome::Disconnected => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if disconnected {
            self.degrade_refresh_worker("后台刷新线程意外退出");
            if self.applied_base_generation < self.base_generation {
                let request = self.current_base_request(false);
                results.push(WorkerResult::Base(Box::new(refresh::run_base_job(
                    &self.note(),
                    &request,
                ))));
            }
            if self.applied_list_generation < self.list_generation
                && !self.query.text.trim().is_empty()
            {
                let request = ListRequest {
                    generation: self.list_generation,
                    vault_root: self.vault_root.clone(),
                    query: self.query.clone(),
                };
                results.push(WorkerResult::List(Box::new(refresh::run_list_job(
                    &self.note(),
                    &request,
                ))));
            }
        }
        let mut applied = false;
        for result in results {
            match result {
                WorkerResult::Base(base) => {
                    let before = self.applied_base_generation;
                    self.apply_base_result(*base);
                    if self.applied_base_generation != before {
                        applied = true;
                    }
                }
                WorkerResult::List(list) => {
                    let before = self.applied_list_generation;
                    self.apply_list_result(*list);
                    if self.applied_list_generation != before {
                        applied = true;
                    }
                }
            }
        }
        applied
    }

    /// Non-blocking poll used by `render_ui`/`tick` (and tests needing one pass).
    pub fn poll_refresh(&mut self) -> bool {
        self.poll_refresh_results()
    }

    /// Test/harness helper: block the calling thread until no refresh is pending
    /// or `timeout` elapses. Production UI code never calls this.
    pub fn pump_refresh(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            self.poll_refresh_results();
            if !self.is_refreshing() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    // ---------------------------------------------------------------------
    // Opening notes / navigation
    // ---------------------------------------------------------------------

    fn reset_note_forms(&mut self) {
        self.metadata_form = self.session.as_ref().and_then(|s| s.metadata_form());
        self.metadata_error = None;
        self.verify_form = VerifyForm::default();
        self.verify_error = None;
        self.trust_basis.clear();
        self.trust_error = None;
        self.editing_block = None;
        self.conflict_show_diff = false;
        self.conflict_error = None;
        self.delete_intent.clear();
        self.delete_error = None;
        self.pending_confirm = None;
        self.pending_confirm_error = None;
        self.export_result = None;
        self.highlight_block = None;
        self.move_ui = MoveUiState {
            new_path: self
                .session
                .as_ref()
                .map(|s| s.path.clone())
                .unwrap_or_default(),
            update_backlinks: true,
            report: None,
            error: None,
        };
    }

    /// Open a note by vault-relative path. Refuses to silently discard unsaved
    /// changes in a different note.
    pub fn open_note_by_path(&mut self, path: &str, focus_block: Option<String>) -> bool {
        if let Some(session) = &self.session {
            if session.path == path {
                // Same note: keep the editing buffer intact (even when dirty).
                self.view = View::Notes;
                return true;
            }
            if self.any_dirty() {
                self.set_status("当前笔记有未保存修改：请先保存，或点击“放弃修改”后再切换笔记");
                return false;
            }
        }
        let note = self.note();
        let mode = self.default_editor_mode;
        match NoteSession::open_by_path(&note, path, mode) {
            Ok(session) => {
                self.session = Some(session);
                self.view = View::Notes;
                self.reset_note_forms();
                self.highlight_block = focus_block;
                self.refresh_backlinks();
                self.set_status(format!("已打开：{path}"));
                true
            }
            Err(err) => {
                self.push_error(err);
                false
            }
        }
    }

    pub fn open_note_by_id(&mut self, id: &str) -> bool {
        let note = self.note();
        match note.read_by_id(id) {
            Ok(read) => self.open_note_by_path(&read.path, None),
            Err(err) => {
                self.push_error(format!("无法打开笔记 {id}：{}", format_core_error(&err)));
                false
            }
        }
    }

    pub fn close_session(&mut self) {
        self.session = None;
        self.reset_note_forms();
        self.backlinks = None;
        self.outbound.clear();
        self.refresh_graph();
    }

    pub fn goto_review(&mut self, filter: ReviewFilter) {
        self.review_filter = filter;
        self.view = View::Review;
        self.refresh_review();
    }

    /// Snapshot the current local body and metadata draft into a pending
    /// conflict so saving a copy / diffing always uses the latest edits.
    fn refresh_conflict_snapshot(&mut self) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        if session.conflict.is_none() {
            return;
        }
        let local_body = session.buffer.body();
        let local_metadata = self.metadata_form.clone();
        if let Some(info) = session.conflict.as_mut() {
            info.local_body = local_body;
            if local_metadata.is_some() {
                info.local_metadata = local_metadata.map(Box::new);
            }
        }
    }

    /// Notification click: mark read, then jump to the matching review filter.
    pub fn apply_navigation_target(&mut self, target: NavigationTarget) {
        self.review_filter = review_filter_for_nav(target);
        self.view = View::Review;
        self.refresh_review();
        self.set_status(format!("已跳转到评审视图：{}", nav_target_label(target)));
    }

    pub fn click_notification(&mut self, id: &str) {
        let target = self
            .runtime
            .notifications()
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.target);
        if let Err(err) = self.runtime.mark_notification_read(id) {
            self.notif_message = Some(format!("标记已读失败：{err}"));
            return;
        }
        match target {
            Some(target) => self.apply_navigation_target(target),
            None => self.notif_message = Some("通知已不存在".to_string()),
        }
    }

    pub fn mark_all_notifications_read(&mut self) {
        let unread: Vec<String> = self
            .runtime
            .notifications()
            .iter()
            .filter(|n| !n.read)
            .map(|n| n.id.clone())
            .collect();
        if unread.is_empty() {
            self.notif_message = Some("没有未读通知".to_string());
            return;
        }
        let mut failed = Vec::new();
        for id in &unread {
            if let Err(err) = self.runtime.mark_notification_read(id) {
                failed.push(err.to_string());
            }
        }
        self.notif_message = if failed.is_empty() {
            Some(format!("已将 {} 条通知标为已读", unread.len()))
        } else {
            Some(format!("部分通知标记失败：{}", failed.join("；")))
        };
    }

    pub fn unread_notification_count(&self) -> usize {
        self.runtime
            .notifications()
            .iter()
            .filter(|n| !n.read)
            .count()
    }

    pub fn review_count(&self) -> usize {
        self.review.items.len()
    }

    // ---------------------------------------------------------------------
    // Inline link / embed clicks
    // ---------------------------------------------------------------------

    pub fn handle_inline_click(&mut self, click: InlineClick) {
        let outbound = self.outbound.clone();
        let link = outbound.iter().find(|l| l.raw == click.raw).cloned();
        match link {
            Some(link) if link.resolved => match &link.target_path {
                Some(path) => {
                    let same_note = self.session.as_ref().is_some_and(|s| &s.path == path);
                    if same_note {
                        if let Some(block) = &link.target_block {
                            self.highlight_block = Some(block.clone());
                            self.set_status(format!("跳转到本文块 #^{block}"));
                        } else if let Some(heading) = &link.target_heading {
                            self.set_status(format!("跳转到本文标题「{heading}」"));
                        }
                    } else {
                        let path = path.clone();
                        self.open_note_by_path(&path, link.target_block.clone());
                    }
                }
                None => self.set_status(format!("链接已解析但缺少目标路径：{}", click.raw)),
            },
            Some(link) => {
                let status = link.status_label();
                self.set_status(format!(
                    "链接未解析（{status}）：{}；已打开评审视图的链接结构问题",
                    click.raw
                ));
                self.goto_review(ReviewFilter::LinkStructure);
            }
            None => {
                if click.is_external || crate::security::is_external_target(&click.target) {
                    match crate::security::open_external_url(&click.target) {
                        Ok(()) => {
                            self.set_status(format!("已在系统浏览器打开外部链接：{}", click.target))
                        }
                        Err(err) => self.set_status(err),
                    }
                } else {
                    self.set_status(format!(
                        "链接目标未在当前索引中解析（可能是未保存的链接修改或附件）；未打开：{}",
                        click.raw
                    ));
                }
            }
        }
    }

    // ---------------------------------------------------------------------
    // Save / conflict / verify / trust / archive / move / delete
    // ---------------------------------------------------------------------

    pub fn handle_save_outcome(&mut self, outcome: SaveOutcome, action: &str) -> bool {
        match outcome {
            SaveOutcome::Saved { warnings, .. } => {
                self.metadata_error = None;
                self.verify_error = None;
                self.trust_error = None;
                self.metadata_form = self.session.as_ref().and_then(|s| s.metadata_form());
                self.editing_block = None;
                self.conflict_show_diff = false;
                self.conflict_error = None;
                self.move_ui.report = None;
                self.move_ui.error = None;
                if let Some(session) = &self.session {
                    self.move_ui.new_path = session.path.clone();
                }
                let mut message = format!("{action}已保存（revision 已更新）");
                if !warnings.is_empty() {
                    message.push_str(&format!("；警告：{}", warnings.join("；")));
                }
                self.set_status(message);
                self.refresh_all();
                true
            }
            SaveOutcome::NoChanges => {
                self.set_status("没有需要保存的修改");
                false
            }
            SaveOutcome::Conflict(info) => {
                self.conflict_show_diff = false;
                self.conflict_error = None;
                // Carry the latest local body + metadata draft with the conflict.
                self.refresh_conflict_snapshot();
                self.set_status(info.message.clone());
                false
            }
            SaveOutcome::Failed(err) => {
                self.set_status(format!("{action}失败：{err}"));
                false
            }
        }
    }

    /// Save the body (when dirty) together with changed metadata fields.
    /// Returns true only when the core reported a successful save.
    pub fn save_body_and_metadata(&mut self) -> bool {
        let Some(session) = &self.session else {
            return false;
        };
        if !session.buffer.is_dirty() && !self.any_dirty() {
            self.set_status("没有需要保存的修改");
            return false;
        }
        let note = self.note();
        let form = self
            .metadata_form
            .clone()
            .or_else(|| session.metadata_form())
            .unwrap_or_else(|| MetadataForm {
                title: session.title.clone(),
                summary: String::new(),
                kind: NoteKind::Knowledge,
                status: note_core::model::NoteStatus::Active,
                tags: String::new(),
                applies_to: String::new(),
                sources: String::new(),
                review_after: String::new(),
                expires_at: String::new(),
                superseded_by: String::new(),
            });
        // Ensure a subsequent conflict snapshot sees exactly the form being
        // submitted even if the draft field was missing.
        if self.metadata_form.is_none() {
            self.metadata_form = Some(form.clone());
        }
        let outcome = self
            .session
            .as_mut()
            .unwrap()
            .save_body_and_metadata(&note, &form);
        self.handle_save_outcome(outcome, "保存")
    }

    pub fn save_body_only(&mut self) {
        let note = self.note();
        let Some(session) = &mut self.session else {
            return;
        };
        let outcome = session.save_body(&note);
        self.handle_save_outcome(outcome, "保存正文");
    }

    pub fn save_metadata_only(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        if session.metadata.is_none() {
            self.metadata_error =
                Some("未纳管笔记没有可编辑的元数据；请先纳管（adopt）".to_string());
            return;
        }
        if session.buffer.is_dirty() {
            self.metadata_error = Some(
                "正文有未保存修改：请点击顶部“保存”一并保存正文与元数据（仅保存元数据会重新加载正文并丢弃未保存的正文修改）"
                    .to_string(),
            );
            return;
        }
        let note = self.note();
        let form = self.metadata_form.clone().unwrap_or_else(|| {
            session
                .metadata_form()
                .expect("metadata form for managed note")
        });
        let outcome = self.session.as_mut().unwrap().save_metadata(&note, &form);
        if let SaveOutcome::Failed(err) = &outcome {
            self.metadata_error = Some(err.clone());
        }
        self.handle_save_outcome(outcome, "保存元数据");
    }

    pub fn submit_verify(&mut self) {
        if self.any_dirty() {
            let message = "当前有未保存的正文/元数据修改：请先点击“保存”（或放弃修改）后再标记已核实，避免编辑丢失".to_string();
            self.verify_error = Some(message.clone());
            self.set_status(message);
            return;
        }
        let input = match self.verify_form.build_input() {
            Ok(input) => input,
            Err(err) => {
                self.verify_error = Some(err);
                return;
            }
        };
        let note = self.note();
        let Some(session) = &mut self.session else {
            return;
        };
        let outcome = session.verify_note(&note, input);
        if let SaveOutcome::Failed(err) = &outcome {
            self.verify_error = Some(err.clone());
        }
        if self.handle_save_outcome(outcome, "标记已核实") {
            self.verify_form = VerifyForm::default();
            self.verify_error = None;
        }
    }

    pub fn submit_trust(&mut self, trusted: bool) {
        if self.any_dirty() {
            let message = "当前有未保存的正文/元数据修改：请先点击“保存”（或放弃修改）后再做信任评审，避免编辑丢失".to_string();
            self.trust_error = Some(message.clone());
            self.set_status(message);
            return;
        }
        let input = match crate::metadata_form::build_trust_input(trusted, &self.trust_basis) {
            Ok(input) => input,
            Err(err) => {
                self.trust_error = Some(err);
                return;
            }
        };
        let note = self.note();
        let Some(session) = &mut self.session else {
            return;
        };
        let outcome = session.set_trust(&note, input);
        if let SaveOutcome::Failed(err) = &outcome {
            self.trust_error = Some(err.clone());
        }
        if self.handle_save_outcome(
            outcome,
            if trusted {
                "信任提升"
            } else {
                "信任降级"
            },
        ) {
            self.trust_basis.clear();
            self.trust_error = None;
        }
    }

    /// Archive = save the metadata form with `status: archived` (together with
    /// any pending body/metadata edits, so nothing is silently discarded).
    /// The note stays in the vault; this is not a delete.
    pub fn archive_current(&mut self) {
        if self.session.as_ref().is_none_or(|s| s.metadata.is_none()) {
            self.set_status("未纳管笔记不能归档；请先纳管（adopt）");
            return;
        }
        if let Some(form) = self.metadata_form.as_mut() {
            form.status = note_core::model::NoteStatus::Archived;
        }
        if self.metadata_form.is_none() {
            self.metadata_form = self.session.as_ref().and_then(|s| s.metadata_form());
            if let Some(form) = self.metadata_form.as_mut() {
                form.status = note_core::model::NoteStatus::Archived;
            }
        }
        self.save_body_and_metadata();
    }

    pub fn adopt_current(&mut self) {
        let Some(path) = self.session.as_ref().map(|s| s.path.clone()) else {
            return;
        };
        if self.any_dirty() {
            self.set_status(
                "当前有未保存的正文/元数据修改：纳管会保留磁盘原文作为正文；请先放弃修改（还原）或保存后再纳管",
            );
            return;
        }
        let note = self.note();
        let result = match self.session.as_mut() {
            Some(session) => session.adopt(&note, None),
            None => return,
        };
        match result {
            Ok(()) => {
                self.metadata_form = self.session.as_ref().and_then(|s| s.metadata_form());
                self.set_status(format!("已纳管：{path}（已分配稳定 ID 与系统字段）"));
                self.refresh_all();
            }
            Err(err) => self.set_status(format!("纳管失败：{err}")),
        }
    }

    pub fn move_current(&mut self) {
        if self.any_dirty() {
            let message =
                "当前有未保存的正文/元数据修改：请先保存或放弃修改后再重命名/移动，避免编辑丢失";
            self.move_ui.error = Some(message.to_string());
            self.set_status(message);
            return;
        }
        let note = self.note();
        let new_path = self.move_ui.new_path.clone();
        let update_backlinks = self.move_ui.update_backlinks;
        let Some(session) = &mut self.session else {
            return;
        };
        let outcome = session.move_to(&note, &new_path, update_backlinks);
        match outcome {
            MoveOutcome::Moved {
                old_path,
                new_path,
                backlinks,
                warnings,
                ..
            } => {
                self.move_ui.report = Some(MoveReportView {
                    old_path: old_path.clone(),
                    new_path: new_path.clone(),
                    updated: backlinks.updated.clone(),
                    failed: backlinks
                        .failed
                        .iter()
                        .map(|f| (f.path.clone(), f.error_code.clone(), f.message.clone()))
                        .collect(),
                    warnings: warnings.clone(),
                });
                self.move_ui.error = None;
                self.move_ui.new_path = new_path.clone();
                self.metadata_form = self.session.as_ref().and_then(|s| s.metadata_form());
                self.metadata_error = None;
                let mut message = format!(
                    "已移动：{old_path} → {new_path}；入站链接更新 {} 篇，失败 {} 篇",
                    backlinks.updated.len(),
                    backlinks.failed.len()
                );
                if !backlinks.failed.is_empty() {
                    message
                        .push_str("（部分失败，非事务，未回滚；请查看报告并用 doctor 检查断链）");
                }
                if !warnings.is_empty() {
                    message.push_str(&format!("；警告：{}", warnings.join("；")));
                }
                self.set_status(message);
                self.refresh_all();
            }
            MoveOutcome::Conflict(info) => {
                self.conflict_show_diff = false;
                self.move_ui.error =
                    Some("移动被拒绝：revision 冲突（未移动文件，未覆盖磁盘修改）".to_string());
                self.set_status(info.message);
            }
            MoveOutcome::Failed(err) => {
                self.move_ui.error = Some(err.clone());
                self.set_status(format!("移动失败：{err}"));
            }
        }
    }

    /// Enter the delete confirmation state for the current note. The
    /// idempotency key is minted once here and reused for every retry until the
    /// delete succeeds or the user explicitly cancels/closes the note.
    pub fn begin_delete_confirmation(&mut self) {
        if self.session.as_ref().is_none_or(|s| s.metadata.is_none()) {
            self.set_status("未纳管笔记不能删除；只有纳管笔记支持直接删除（ID 幂等保护）");
            return;
        }
        self.delete_error = None;
        self.delete_intent.arm(|| Ulid::generate().to_string());
    }

    /// Explicitly cancel the delete confirmation: forgets the intent and key so
    /// a later delete starts with a fresh idempotency key.
    pub fn cancel_delete_confirmation(&mut self) {
        self.delete_intent.clear();
        self.delete_error = None;
    }

    pub fn confirm_delete(&mut self) {
        if !self.delete_intent.is_armed() {
            return;
        }
        if self.any_dirty() {
            let message =
                "当前有未保存的正文/元数据修改：请先保存或放弃修改后再删除（或先取消删除）"
                    .to_string();
            self.delete_error = Some(message.clone());
            self.set_status(message);
            return;
        }
        let Some(key) = self
            .delete_intent
            .key_for_attempt(|| Ulid::generate().to_string())
        else {
            return;
        };
        let note = self.note();
        let Some(session) = &mut self.session else {
            return;
        };
        let outcome = session.delete_note(&note, &key);
        match outcome {
            DeleteOutcome::Deleted {
                already_deleted,
                warnings,
            } => {
                let id = self
                    .session
                    .as_ref()
                    .and_then(|s| s.note_id.clone())
                    .unwrap_or_default();
                self.delete_intent.on_success();
                self.delete_error = None;
                let mut message = if already_deleted {
                    format!("笔记 {id} 已删除（幂等重放）")
                } else {
                    format!("笔记 {id} 已直接删除（无回收站，不可恢复）")
                };
                if !warnings.is_empty() {
                    message.push_str(&format!("；警告：{}", warnings.join("；")));
                }
                self.set_status(message);
                self.close_session();
                self.refresh_all();
            }
            DeleteOutcome::Conflict(info) => {
                // Keep the idempotency key: re-arming retries with the same key.
                self.delete_intent.on_conflict();
                self.delete_error = Some(
                    "删除被拒绝：revision 冲突（磁盘笔记未被删除）；重新确认删除时会沿用同一幂等键"
                        .to_string(),
                );
                self.set_status(info.message);
            }
            DeleteOutcome::Failed(err) => {
                // Keep confirmation armed + same key for an immediate retry.
                self.delete_intent.on_failure();
                self.delete_error = Some(format!("删除失败：{err}（重试会沿用同一幂等键）"));
                self.set_status(format!("删除失败：{err}"));
            }
        }
    }

    pub fn resolve_conflict(&mut self, choice: ConflictChoice) {
        if matches!(choice, ConflictChoice::Cancel) {
            let note = self.note();
            if let Some(session) = self.session.as_mut() {
                let _ = session.resolve_conflict(&note, ConflictChoice::Cancel);
            }
            self.conflict_show_diff = false;
            self.set_status("已取消本次选择：冲突仍在，保存仍被保护，不会静默覆盖磁盘");
            return;
        }
        // Refresh the stored local body/metadata snapshot so "keep my copy"
        // and the diff always reflect the latest edits and drafts.
        self.refresh_conflict_snapshot();
        let note = self.note();
        let Some(session) = &mut self.session else {
            return;
        };
        let resolution = session.resolve_conflict(&note, choice);
        match resolution {
            ConflictResolution::Reloaded => {
                self.metadata_form = self.session.as_ref().and_then(|s| s.metadata_form());
                self.editing_block = None;
                self.conflict_show_diff = false;
                self.conflict_error = None;
                self.metadata_error = None;
                if let Some(session) = &self.session {
                    self.move_ui.new_path = session.path.clone();
                }
                self.set_status("已重新加载磁盘版本，本地未保存修改已丢弃");
                self.refresh_all();
            }
            ConflictResolution::SavedCopy { note_id, path } => {
                self.metadata_form = self.session.as_ref().and_then(|s| s.metadata_form());
                self.editing_block = None;
                self.conflict_show_diff = false;
                self.conflict_error = None;
                self.set_status(format!(
                    "已把本地正文与元数据草稿另存为新笔记：{path}（id {note_id}）；原笔记已从磁盘重新加载，未被覆盖"
                ));
                self.refresh_all();
            }
            ConflictResolution::SavedCopyReloadFailed {
                note_id,
                path,
                error,
            } => {
                // Keep the conflict, the local buffer and the metadata draft;
                // never claim the original was reloaded.
                let message = format!(
                    "本地正文与元数据草稿已另存为新笔记：{path}（id {note_id}）；但原笔记从磁盘重新加载失败：{error}。原笔记的冲突状态与本地未保存编辑仍保留，未显示为已重新加载；可稍后重试“重新加载”或关闭笔记。"
                );
                self.conflict_error = Some(message.clone());
                self.set_status(message);
                self.refresh_all();
            }
            ConflictResolution::SavedCopyIncomplete {
                note_id,
                path,
                error,
            } => {
                let message = format!(
                    "本地副本已创建：{path}（id {note_id}），但部分本地元数据草稿未能写入副本：{error}。原笔记的冲突状态与本地草稿仍保留，未重新加载原笔记；请检查草稿字段（如 superseded_by）后重试或关闭笔记。"
                );
                self.conflict_error = Some(message.clone());
                self.set_status(message);
                self.refresh_all();
            }
            ConflictResolution::Cancelled => {
                self.conflict_show_diff = false;
            }
            ConflictResolution::Failed(err) => {
                self.conflict_error = Some(err.clone());
                self.set_status(err);
            }
        }
    }

    pub fn take_over_lease(&mut self) {
        let note = self.note();
        let Some(session) = &mut self.session else {
            return;
        };
        match session.take_over_lease(&note) {
            Ok(result) => {
                if result.invalidated {
                    self.set_status(if result.marker_used {
                        "已接管：AI 租约已失效（使用撤销标记），旧 AI token 将被拒绝".to_string()
                    } else {
                        "已接管：AI 租约已失效，旧 AI token 将被拒绝".to_string()
                    });
                } else {
                    self.set_status("当前没有生效中的 AI 租约；已刷新租约状态");
                }
                self.refresh_all();
            }
            Err(err) => self.set_status(format!("接管失败：{err}")),
        }
    }

    pub fn discard_unsaved_changes(&mut self) {
        if self
            .session
            .as_ref()
            .is_some_and(|session| session.conflict.is_some())
        {
            // While a conflict is pending, "discard" means explicitly reload the
            // disk version (never leave a half-resolved conflict behind).
            self.resolve_conflict(ConflictChoice::Reload);
            return;
        }
        let Some(session) = &mut self.session else {
            return;
        };
        session.discard_unsaved();
        self.metadata_form = self.session.as_ref().and_then(|s| s.metadata_form());
        self.metadata_error = None;
        self.editing_block = None;
        self.set_status("已放弃未保存的修改（恢复为上次加载/保存的内容）");
    }

    pub fn export_current(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let Some(id) = session.note_id.clone() else {
            let msg = "未纳管笔记没有稳定 ID，无法导出 HTML；请先纳管（adopt）".to_string();
            self.export_result = Some(Err(msg.clone()));
            self.set_status(msg);
            return;
        };
        let title = session
            .metadata
            .as_ref()
            .map(|m| m.title.clone())
            .unwrap_or_else(|| session.title.clone());
        let note = self.note();
        let result = export_note_html_to_vault(&note, &id, &title);
        match &result {
            Ok(path) => {
                let suffix = if self.any_dirty() {
                    "（注意：当前有未保存修改，导出内容为磁盘上已保存的版本；请先保存以包含最新修改）"
                } else {
                    ""
                };
                self.set_status(format!("已导出 HTML：{}{suffix}", path.display()));
            }
            Err(err) => self.set_status(err.clone()),
        }
        self.export_result = Some(result);
    }

    // ---------------------------------------------------------------------
    // New note / settings / notifications / patrol
    // ---------------------------------------------------------------------

    pub fn open_new_note_dialog(&mut self) {
        self.new_note_form = NewNoteForm::fresh();
        self.new_note_error = None;
        self.new_note_open = true;
    }

    pub fn create_note_from_form(&mut self) {
        let title = self.new_note_form.title.trim().to_string();
        if title.is_empty() {
            self.new_note_error = Some("标题不能为空".to_string());
            return;
        }
        let path_text = self.new_note_form.path.trim();
        let input = CreateInput {
            title,
            body: self.new_note_form.body.clone(),
            path: if path_text.is_empty() {
                None
            } else {
                Some(path_text.to_string())
            },
            tags: split_tags_input(&self.new_note_form.tags),
            kind: Some(self.new_note_form.kind),
            idempotency_key: Some(self.new_note_form.idempotency_key.clone()),
            ..CreateInput::default()
        };
        let note = self.note();
        match note.create(input, Actor::Human) {
            Ok(created) => {
                let path = created.note.path.clone();
                self.new_note_open = false;
                self.new_note_error = None;
                self.new_note_form = NewNoteForm::fresh();
                self.refresh_all();
                self.set_status(format!("已新建笔记：{path}（默认未核实、未信任）"));
                if !self.any_dirty() {
                    // Open by path (single-file read); refresh/list work stays async.
                    self.open_note_by_path(&path, None);
                } else {
                    self.set_status(format!(
                        "已新建笔记：{path}；当前笔记有未保存修改，未自动切换（新笔记已出现在列表）"
                    ));
                }
            }
            Err(err) => {
                self.new_note_error = Some(format!("新建失败：{}", format_core_error(&err)));
            }
        }
    }

    pub fn apply_stdio(&mut self, enabled: bool, mode: McpWriteMode) {
        let old_enabled = self.stdio_enabled;
        let old_mode = self.stdio_mode;
        let mut note = self.runtime.note().clone();
        match note.set_stdio_config(enabled, Some(mode)) {
            Ok(config) => {
                self.stdio_enabled = config.mcp.stdio.enabled;
                self.stdio_mode = config.mcp.stdio.mode;
                self.stdio_error = None;
                self.stdio_ok = Some(format!(
                    "stdio MCP 已{}（写入模式：{}）；已写入 vault 的 .note/config.toml。关闭桌面应用后 `note mcp --vault <路径>` 仍可使用",
                    if self.stdio_enabled {
                        "开启"
                    } else {
                        "关闭"
                    },
                    stdio_mode_label(self.stdio_mode)
                ));
                self.set_status(format!(
                    "stdio MCP 配置已保存（{}，{}）",
                    if self.stdio_enabled {
                        "开启"
                    } else {
                        "关闭"
                    },
                    stdio_mode_label(self.stdio_mode)
                ));
            }
            Err(err) => {
                self.stdio_enabled = old_enabled;
                self.stdio_mode = old_mode;
                self.stdio_error = Some(format!("保存 stdio 配置失败（已保留原值）：{err}"));
                self.stdio_ok = None;
            }
        }
    }

    pub fn apply_http_settings(&mut self) {
        let base = self.runtime.settings().clone();
        let candidate = match apply_http_form(&base, &self.http_form) {
            Ok(candidate) => candidate,
            Err(err) => {
                self.settings_error = Some(err);
                self.settings_ok = None;
                return;
            }
        };
        match try_update_settings(&mut self.runtime, candidate) {
            Ok(effective) => {
                self.http_status = self.runtime.http_status();
                // Only resync the HTTP draft; leave any unsaved background/patrol
                // draft edits in the other section untouched.
                self.http_form = HttpForm::from_settings(&effective.http);
                self.settings_error = None;
                self.settings_ok = Some(format!(
                    "HTTP MCP 设置已保存；当前状态：{}",
                    http_status_text(&self.http_status)
                ));
                self.set_status(format!(
                    "HTTP MCP 设置已保存；当前状态：{}",
                    http_status_text(&self.http_status)
                ));
                self.refresh_tray_status();
            }
            Err(err) => {
                self.http_status = self.runtime.http_status();
                self.settings_error = Some(err);
                self.settings_ok = None;
                self.refresh_tray_status();
            }
        }
    }

    pub fn apply_background_settings(&mut self) {
        let base = self.runtime.settings().clone();
        let candidate = match apply_background_form(&base, &self.background_form) {
            Ok(candidate) => candidate,
            Err(err) => {
                self.settings_error = Some(err);
                self.settings_ok = None;
                return;
            }
        };
        match try_update_settings(&mut self.runtime, candidate) {
            Ok(effective) => {
                self.http_status = self.runtime.http_status();
                // Only resync the background/patrol draft; keep unsaved HTTP draft
                // edits (e.g. a freshly generated token not yet saved) intact.
                self.background_form = BackgroundForm::from_settings(&effective.background);
                self.settings_error = None;
                self.settings_ok = Some(if effective.background.patrol.enabled {
                    "后台与巡检设置已保存并生效".to_string()
                } else {
                    "后台设置已保存；巡检未启用".to_string()
                });
                self.set_status("后台与巡检设置已保存");
                self.refresh_tray_status();
            }
            Err(err) => {
                // Runtime kept the old effective settings. Keep the user's draft
                // (like the HTTP form) so nothing typed is lost; the settings
                // page separately shows the effective values and this error.
                self.settings_error = Some(err);
                self.settings_ok = None;
                self.set_status("后台与巡检设置保存失败（草稿已保留，旧设置继续生效）");
                self.refresh_tray_status();
            }
        }
    }

    pub fn toggle_notifications_paused(&mut self) {
        let paused = !self
            .runtime
            .settings()
            .background
            .patrol
            .notifications_paused;
        match self.runtime.set_notifications_paused(paused) {
            Ok(()) => {
                self.background_form.notifications_paused = paused;
                self.set_status(if paused {
                    "已暂停系统通知（应用内通知记录继续按设置保留）"
                } else {
                    "已恢复系统通知"
                });
                self.refresh_tray_status();
            }
            Err(err) => {
                self.push_error(format!("切换通知暂停状态失败：{err}"));
            }
        }
    }

    /// True while an immediate patrol request is submitted and no completion /
    /// error event has been polled yet. Purely a UI hint: it never blocks and
    /// does not affect whether the scheduler runs the patrol.
    pub fn patrol_in_flight(&self) -> bool {
        self.patrol_requested_at
            .is_some_and(|since| since.elapsed() < Duration::from_secs(120))
    }

    /// Submit an immediate read-only patrol request to the runtime's always-on
    /// scheduler thread and return immediately. Nothing (doctor, notifications,
    /// state persistence) runs on the UI thread here; results arrive through the
    /// regular `poll_events()` path as `RuntimeEvent::PatrolCompleted(run)` /
    /// `NotificationAdded` / `Error { source: "patrol" }`, which update the
    /// status line, `runtime.recent_patrol()` and the in-app notification list.
    ///
    /// The request is honored even when scheduled patrol is disabled (same as
    /// the old synchronous trigger); repeated requests are coalesced by runtime.
    pub fn request_patrol_now(&mut self) {
        self.patrol_error = None;
        match self.runtime.request_patrol_now() {
            Ok(()) => {
                self.patrol_requested_at = Some(Instant::now());
                self.set_status(
                    "已提交立即巡检请求：后台调度线程将执行只读巡检（不阻塞界面），完成后自动更新“最近一次巡检”和通知",
                );
            }
            Err(err) => {
                self.patrol_requested_at = None;
                let message = format!("立即运行巡检失败：{err}");
                self.patrol_error = Some(message.clone());
                self.set_status(message);
            }
        }
    }

    // ---------------------------------------------------------------------
    // Runtime / tray polling
    // ---------------------------------------------------------------------

    fn poll_runtime_and_tray_quiet(&mut self) {
        let events = self.runtime.poll_events();
        let mut needs_refresh = false;
        let mut check_external = false;
        for event in events {
            match event {
                RuntimeEvent::VaultChanged => {
                    needs_refresh = true;
                    check_external = true;
                }
                RuntimeEvent::HttpStatusChanged(status) => {
                    self.http_status = status;
                }
                RuntimeEvent::PatrolCompleted(run) => {
                    // Manual requests are fulfilled here (async): clear the
                    // in-flight hint and surface the result through the existing
                    // status / recent_patrol mirror path.
                    self.patrol_requested_at = None;
                    self.patrol_error = None;
                    self.set_status(format!("后台巡检完成：{}", run.summary));
                }
                RuntimeEvent::NotificationAdded(notification) => {
                    self.set_status(format!("新通知：{}", notification.title));
                }
                RuntimeEvent::Error { source, message } => {
                    self.push_error(format!("后台错误（{source}）：{message}"));
                    if source == "patrol" {
                        // A failed patrol cycle (manual or scheduled) emits only
                        // an Error event, never PatrolCompleted: always clear the
                        // in-flight hint and surface the failure in patrol UI.
                        self.patrol_requested_at = None;
                        self.patrol_error = Some(format!("巡检失败：{message}"));
                    }
                    if source == "autostart" || source == "http" || source == "settings" {
                        self.settings_error = Some(message);
                    }
                }
            }
        }
        if self.http_status != self.runtime.http_status() {
            self.http_status = self.runtime.http_status();
        }
        if needs_refresh {
            self.refresh_all();
        }
        if check_external {
            self.sync_open_note_external();
        }
    }

    pub fn poll_runtime_and_tray(&mut self, ctx: &egui::Context) {
        self.poll_runtime_and_tray_quiet();
        let actions = self
            .tray
            .as_ref()
            .map(|tray| tray.poll_actions())
            .unwrap_or_default();
        for action in actions {
            match action {
                TrayAction::OpenWindow => self.show_window(ctx),
                TrayAction::ToggleNotifications => self.toggle_notifications_paused(),
                // Tray "exit" uses the exact same dirty-check dialog as the top
                // bar exit and window close; if the window is hidden it is shown
                // first so the confirmation is visible.
                TrayAction::Exit => self.request_exit(ctx),
            }
        }
        self.refresh_tray_status();
    }

    pub fn refresh_tray_status(&mut self) {
        if self.last_tray_update.elapsed() < Duration::from_millis(120) {
            return;
        }
        self.last_tray_update = Instant::now();
        if self.tray.is_none() {
            return;
        }
        let http_text = http_status_text(&self.runtime.http_status());
        let (patrol_text, paused, tooltip) = {
            let settings = self.runtime.settings();
            let patrol_text =
                patrol_status_text(&settings.background, self.runtime.recent_patrol());
            let paused = settings.background.patrol.notifications_paused;
            let tooltip = format!(
                "note — HTTP MCP：{http_text}；巡检：{}",
                if settings.background.patrol.enabled {
                    "已启用"
                } else {
                    "未启用"
                }
            );
            (patrol_text, paused, tooltip)
        };
        let ok = self
            .tray
            .as_mut()
            .is_some_and(|tray| tray.update_status(&http_text, &patrol_text, paused, &tooltip));
        if !ok && self.tray.is_some() {
            // The OS tray no longer accepts updates: degrade to "no tray" so a
            // window close can never hide the app without a way back.
            self.tray = None;
            let message = "系统托盘在运行期失效（更新失败），已停用托盘；此后关窗不再隐藏到后台，改为退出确认/直接退出".to_string();
            self.tray_error = Some(message.clone());
            self.push_error(message);
        }
    }

    /// Check whether the open note changed on disk (watcher event or periodic
    /// poll). Clean buffers reload automatically; dirty buffers show choices.
    pub fn sync_open_note_external(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        if session.conflict.is_some() {
            return;
        }
        let dirty = self.any_dirty();
        let was_deleted = session.external_deleted;
        let note = self.note();
        let outcome = self
            .session
            .as_mut()
            .expect("checked above")
            .check_external_with_dirty(&note, dirty);
        match outcome {
            ExternalSyncOutcome::Unchanged => {}
            ExternalSyncOutcome::Reloaded { title, .. } => {
                self.metadata_form = self.session.as_ref().and_then(|s| s.metadata_form());
                self.editing_block = None;
                self.metadata_error = None;
                self.verify_error = None;
                self.trust_error = None;
                if let Some(session) = &self.session {
                    self.move_ui.new_path = session.path.clone();
                }
                self.set_status(format!(
                    "检测到外部修改：本地无未保存改动，已自动重新加载「{title}」"
                ));
                self.refresh_all();
            }
            ExternalSyncOutcome::Conflict(info) => {
                self.conflict_show_diff = false;
                self.conflict_error = None;
                // Preserve the local metadata draft together with the body.
                self.refresh_conflict_snapshot();
                self.set_status(info.message.clone());
                self.refresh_list();
            }
            ExternalSyncOutcome::Deleted => {
                if !was_deleted {
                    self.set_status(
                        "笔记已在外部被删除或移走；本地缓冲区保留但无法保存，请选择关闭或不保存离开",
                    );
                }
                self.refresh_list();
            }
            ExternalSyncOutcome::Failed(err) => {
                self.set_status(format!("检测外部修改失败：{err}"));
            }
        }
    }

    /// One-shot OS-level enforcement of hidden startup. Safe to call every
    /// tick/render: after the first call the gate is consumed, so it can never
    /// re-hide a window opened later from the tray.
    fn enforce_initial_hidden_visibility(&mut self, ctx: &egui::Context) {
        enforce_hidden_start_visibility(
            ctx,
            &mut self.hidden_start_gate,
            self.tray.is_some(),
            self.window_hidden,
        );
    }

    pub fn show_window(&mut self, ctx: &egui::Context) {
        // Cancel any still-pending initial hide first: opening from the tray
        // must win over a late first-frame hide command.
        self.hidden_start_gate.cancel();
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.window_hidden = false;
    }

    /// True when there are unsaved edits or an unresolved conflict that must
    /// not be dropped without an explicit in-app choice.
    pub fn has_pending_local_work(&self) -> bool {
        self.any_dirty()
            || self
                .session
                .as_ref()
                .is_some_and(|session| session.conflict.is_some())
    }

    pub fn open_confirm(&mut self, kind: PendingConfirm) {
        self.pending_confirm = Some(kind);
        self.pending_confirm_error = None;
    }

    pub fn cancel_confirm(&mut self) {
        let had_confirm = self.pending_confirm.take().is_some();
        self.pending_confirm_error = None;
        if had_confirm {
            self.set_status("已取消操作：未保存的修改与当前笔记均保留");
        }
    }

    /// Apply the user's choice in the in-app Exit/Reload confirmation dialog.
    /// A failed or conflicting save never exits/reloads; the dialog stays open
    /// with the error (for conflicts the conflict panel remains available after
    /// cancelling the dialog).
    pub fn apply_confirm_choice(&mut self, ctx: &egui::Context, choice: ConfirmChoice) {
        let Some(kind) = self.pending_confirm else {
            return;
        };
        match choice {
            ConfirmChoice::Cancel => self.cancel_confirm(),
            ConfirmChoice::Discard => match kind {
                PendingConfirm::Exit => {
                    self.pending_confirm = None;
                    self.pending_confirm_error = None;
                    self.exit_app(ctx);
                }
                PendingConfirm::Reload => {
                    self.finish_confirmed_reload("已放弃未保存的修改并重新加载磁盘版本");
                }
            },
            ConfirmChoice::Save => {
                let saved = self.save_body_and_metadata();
                if saved || !self.any_dirty() {
                    match kind {
                        PendingConfirm::Exit => {
                            self.pending_confirm = None;
                            self.pending_confirm_error = None;
                            self.exit_app(ctx);
                        }
                        PendingConfirm::Reload => {
                            self.finish_confirmed_reload("已保存并重新加载磁盘版本");
                        }
                    }
                } else {
                    let detail = self
                        .status_message
                        .clone()
                        .unwrap_or_else(|| "保存未成功（可能发生冲突或校验失败）".to_string());
                    let action = match kind {
                        PendingConfirm::Exit => "退出",
                        PendingConfirm::Reload => "重新加载",
                    };
                    self.pending_confirm_error = Some(format!(
                        "保存失败，未{action}；未保存的本地内容仍保留：{detail}"
                    ));
                }
            }
        }
    }

    /// Reload after the user chose Save/Discard in the confirmation dialog. If
    /// the disk read fails, keep the note/session as it is, keep the Reload
    /// dialog open with an honest error, and never show a success message.
    fn finish_confirmed_reload(&mut self, success_message: &str) {
        match self.reload_current_from_disk() {
            Ok(()) => self.set_status(success_message),
            Err(err) => {
                self.pending_confirm = Some(PendingConfirm::Reload);
                self.pending_confirm_error = Some(format!(
                    "重新加载失败：{err}；当前笔记状态仍保留，未显示为已重新加载（磁盘版本未能读取）"
                ));
                self.set_status(format!("重新加载失败：{err}"));
            }
        }
    }

    /// Top-bar "退出应用" / tray "退出": if there are unsaved edits or an
    /// unresolved conflict, show the window and ask (save / discard / cancel)
    /// instead of silently discarding edits. Clean exits proceed immediately.
    pub fn request_exit(&mut self, ctx: &egui::Context) {
        if decide_exit_request(self.has_pending_local_work()) == ExitRequest::ConfirmExit {
            if self.window_hidden {
                self.show_window(ctx);
            }
            self.open_confirm(PendingConfirm::Exit);
            self.set_status(
                "当前有未保存的修改或未解决的冲突：退出前请选择“保存并退出”“放弃修改并退出”或“取消”",
            );
        } else {
            self.exit_app(ctx);
        }
    }

    /// Perform the actual exit: stop runtime services and close the window.
    /// Callers must have already obtained explicit confirmation (or verified
    /// there is nothing unsaved to lose).
    pub fn exit_app(&mut self, ctx: &egui::Context) {
        self.pending_confirm = None;
        self.pending_confirm_error = None;
        self.hidden_start_gate.cancel();
        self.explicit_exit = true;
        self.runtime.shutdown();
        self.tray = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    pub fn handle_close_request(&mut self, ctx: &egui::Context) {
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        self.on_close_requested(ctx, close_requested);
    }

    /// Core close-request handling split from input reading so headless tests
    /// can drive it directly without a real windowing event.
    pub fn on_close_requested(&mut self, ctx: &egui::Context, close_requested: bool) {
        if !close_requested {
            return;
        }
        let decision = decide_close_request(
            self.explicit_exit,
            self.runtime.is_background_required(),
            self.tray.is_some(),
            self.has_pending_local_work(),
        );
        match decision {
            CloseDecision::AllowClose => {
                self.pending_confirm = None;
                self.pending_confirm_error = None;
                self.runtime.shutdown();
            }
            CloseDecision::HideToTray => {
                // Hiding preserves the session, unsaved buffer and drafts. No
                // confirmation is needed (nothing is discarded) and any stale
                // exit/reload prompt is dismissed.
                self.pending_confirm = None;
                self.pending_confirm_error = None;
                self.hidden_start_gate.cancel();
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                self.window_hidden = true;
                self.set_status(
                    "窗口已隐藏并驻留后台（托盘可用，未保存的编辑仍保留）；请从托盘菜单“打开窗口”返回，或选择“退出”以完全停止",
                );
            }
            CloseDecision::ConfirmExit => {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.show_window(ctx);
                self.open_confirm(PendingConfirm::Exit);
                self.set_status(
                    "当前有未保存的修改或未解决的冲突：退出前请选择“保存并退出”“放弃修改并退出”或“取消”",
                );
            }
        }
    }

    /// Called from `App::logic` and periodically from `ui` to keep background
    /// polling alive, including while the window is hidden.
    pub fn tick(&mut self, ctx: &egui::Context) {
        // Must run before tray actions are polled below: if an "OpenWindow"
        // action is processed in this same tick, its Visible(true) is queued
        // after the one-shot hide and wins.
        self.enforce_initial_hidden_visibility(ctx);
        self.poll_refresh_results();
        if self
            .patrol_requested_at
            .is_some_and(|since| since.elapsed() >= Duration::from_secs(120))
        {
            // Stale UI hint only (e.g. request lost to an unexpected shutdown).
            self.patrol_requested_at = None;
        }
        self.poll_runtime_and_tray(ctx);
        if self.hidden_start && self.tray.is_none() {
            self.hidden_start = false;
            self.show_window(ctx);
            let reason = self
                .tray_error
                .clone()
                .unwrap_or_else(|| "系统托盘不可用".to_string());
            self.set_status(format!(
                "--hidden 启动但系统托盘不可用（{reason}），已直接显示窗口"
            ));
        }
        if self.last_external_check.elapsed() >= Duration::from_millis(900) {
            self.last_external_check = Instant::now();
            self.sync_open_note_external();
        }
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}

impl NoteApp {
    /// Render one full frame into the root egui `Ui`. Shared by the eframe
    /// `App::ui` implementation and headless `Context::run_ui` tests.
    pub fn render_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // Also enforce here for harnesses that render without calling tick();
        // in eframe, tick() already consumed the gate so this is a no-op.
        self.enforce_initial_hidden_visibility(ctx);
        // Apply ready worker results before drawing so fresh data shows this frame.
        self.poll_refresh_results();
        self.handle_close_request(ctx);
        self.render_top_bar(ui);
        self.render_status_bar(ui);
        self.render_left_sidebar(ui);
        if self.view == View::Notes {
            self.render_right_panel(ui);
        }
        egui::CentralPanel::default().show(ui, |ui| match self.view {
            View::Notes => self.render_notes_center(ui),
            View::Review => self.render_review_view(ui),
            View::Graph => self.render_graph_view(ui),
            View::Notifications => self.render_notifications_view(ui),
            View::Settings => self.render_settings_view(ui),
        });
        self.render_dialogs(ctx);
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}

impl eframe::App for NoteApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.render_ui(ui, &ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.runtime.shutdown();
        self.tray = None;
    }
}

/// Build `eframe::NativeOptions`; `--hidden` starts with an invisible window
/// (shown once the tray is available, or immediately if the tray cannot be
/// created).
///
/// `with_visible(false)` alone is only a hint (the Windows backend has been
/// observed to still show the top-level window), so `NoteApp` additionally
/// sends one `ViewportCommand::Visible(false)` on the first tick/render when
/// hidden startup actually has a usable tray (see `HiddenStartGate`).
pub fn native_options(hidden: bool) -> eframe::NativeOptions {
    let viewport = egui::ViewportBuilder::default()
        .with_title("note")
        .with_app_id("note-desktop")
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([1024.0, 640.0])
        .with_visible(!hidden);
    eframe::NativeOptions {
        viewport,
        ..eframe::NativeOptions::default()
    }
}

/// Public helper for tests/other modules: build the settings draft pair from
/// runtime settings.
pub fn forms_from_settings(settings: &DesktopSettings) -> (HttpForm, BackgroundForm) {
    (
        HttpForm::from_settings(&settings.http),
        BackgroundForm::from_settings(&settings.background),
    )
}

/// Title used in the window header and export fallback.
pub fn display_title_for_path(path: &str) -> String {
    fallback_title_from_path(path)
}

/// Re-exported for UI modules.
pub fn list_kind_label(kind: NoteKind) -> &'static str {
    crate::metadata_form::kind_label(kind)
}

/// Re-exported for UI modules.
pub fn review_item_matches(item: &ReviewItem, filter: ReviewFilter) -> bool {
    filter.matches(item.category)
}
