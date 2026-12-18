//! Read-only patrol engine: doctor-based finding collection, local wall-clock
//! scheduling, dedupe state, in-app notification center and system notification.
//!
//! Patrol never writes Markdown, vault config or any vault file. Its only
//! writes go to the per-user config directory (patrol state JSON). Findings are
//! keyed by stable strings; a key notifies once when it first appears, stays
//! silent while it persists, and notifies again if it recovers and later
//! reappears.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use chrono::{DateTime, Duration as ChronoDuration, Local, LocalResult, NaiveDate, TimeZone, Utc};
use note_core::NoteService;
use note_core::doctor::{DoctorIssue, DoctorReport, run_doctor};
use note_core::model::NoteMetadata;
use serde::{Deserialize, Serialize};
use ulid::Ulid;

use crate::RuntimeEvent;
use crate::error::{Result, RuntimeError};
use crate::notifier::SystemNotifier;
use crate::settings::{PATROL_STATE_FILE_NAME, PatrolSchedule, PatrolScope, atomic_write};

/// Maximum number of in-app notifications kept (newest first).
pub const MAX_NOTIFICATIONS: usize = 200;
/// Maximum number of finding titles appended when title inclusion is enabled.
pub const MAX_TITLES_IN_NOTIFICATION: usize = 5;
/// System notification title (never contains note titles).
pub const SYSTEM_NOTIFICATION_TITLE: &str = "note 巡检";

/// A single deduplicated patrol finding.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PatrolFinding {
    pub key: String,
    pub title: String,
    pub detail: String,
    pub target: crate::settings::NavigationTarget,
}

/// Result of one patrol run.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PatrolRun {
    pub id: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    pub findings: Vec<PatrolFinding>,
    pub new_findings: usize,
    pub total_findings: usize,
    pub summary: String,
    pub notified_system: bool,
    pub system_notification_error: Option<String>,
}

/// One entry in the persisted in-app notification center (newest first).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct InAppNotification {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub title: String,
    pub body: String,
    pub read: bool,
    pub target: crate::settings::NavigationTarget,
}

/// Persisted patrol dedupe/notification state (`patrol-state.json`).
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub(crate) struct PatrolStateFile {
    #[serde(default)]
    pub notified_keys: Vec<String>,
    #[serde(default)]
    pub last_run_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub recent_run: Option<PatrolRun>,
    #[serde(default)]
    pub notifications: Vec<InAppNotification>,
}

/// Snapshot of notification/patrol settings used by the scheduler and the
/// patrol run engine.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PatrolRuntimeConfig {
    pub enabled: bool,
    pub schedule: PatrolSchedule,
    pub scope: PatrolScope,
    pub system_notifications: bool,
    pub in_app_notifications: bool,
    pub include_titles: bool,
    pub paused: bool,
}

impl PatrolRuntimeConfig {
    pub fn from_background(background: &crate::settings::BackgroundSettings) -> Self {
        Self {
            enabled: background.patrol.enabled,
            schedule: background.patrol.schedule.clone(),
            scope: background.patrol.scope.clone(),
            system_notifications: background.system_notifications,
            in_app_notifications: background.in_app_notifications,
            include_titles: background.include_titles_in_notifications,
            paused: background.patrol.notifications_paused,
        }
    }
}

/// State shared between the runtime facade, scheduler thread and watcher.
pub(crate) struct RuntimeShared {
    pub state: Mutex<SharedState>,
    pub wake: Condvar,
    pub run_lock: Mutex<()>,
}

pub(crate) struct SharedState {
    pub events: Vec<RuntimeEvent>,
    pub patrol: PatrolRuntimeConfig,
    pub notified_keys: BTreeSet<String>,
    pub last_run_at: Option<DateTime<Utc>>,
    pub recent_run: Option<PatrolRun>,
    pub notifications: Vec<InAppNotification>,
    pub state_path: PathBuf,
    /// Set by `DesktopRuntime::request_patrol_now`; taken by the scheduler
    /// thread before it runs a manual patrol. Transient (never persisted):
    /// repeated requests coalesce into one pending flag.
    pub manual_patrol_request: bool,
}

impl SharedState {
    pub(crate) fn snapshot_file(&self) -> PatrolStateFile {
        PatrolStateFile {
            notified_keys: self.notified_keys.iter().cloned().collect(),
            last_run_at: self.last_run_at,
            recent_run: self.recent_run.clone(),
            notifications: self.notifications.clone(),
        }
    }
}

impl RuntimeShared {
    pub fn new(
        config: PatrolRuntimeConfig,
        state_file: &PatrolStateFile,
        state_path: PathBuf,
    ) -> Arc<Self> {
        let notified_keys: BTreeSet<String> = state_file.notified_keys.iter().cloned().collect();
        let last_run_at = state_file
            .last_run_at
            .or_else(|| state_file.recent_run.as_ref().map(|run| run.finished_at));
        Arc::new(Self {
            state: Mutex::new(SharedState {
                events: Vec::new(),
                patrol: config,
                notified_keys,
                last_run_at,
                recent_run: state_file.recent_run.clone(),
                notifications: state_file.notifications.clone(),
                state_path,
                manual_patrol_request: false,
            }),
            wake: Condvar::new(),
            run_lock: Mutex::new(()),
        })
    }

    pub fn lock_state(&self) -> MutexGuard<'_, SharedState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    pub fn push_event(&self, event: RuntimeEvent) {
        self.lock_state().events.push(event);
    }

    /// Signal the always-running scheduler thread that a manual patrol was
    /// requested. Only sets a coalescing flag and wakes the thread; the caller
    /// never scans the vault. Requests arriving before the scheduler takes the
    /// flag merge into one run; requests arriving while a run is executing set
    /// the flag again and are honored by one follow-up run (still serialized on
    /// the scheduler thread and via `run_lock`).
    pub fn request_patrol(&self) {
        let mut state = self.lock_state();
        state.manual_patrol_request = true;
        self.wake.notify_all();
    }
}

// ---------------------------------------------------------------------------
// State file persistence
// ---------------------------------------------------------------------------

fn state_path_for(config_dir: &Path) -> PathBuf {
    config_dir.join(PATROL_STATE_FILE_NAME)
}

/// Load patrol state. Missing files yield defaults. A corrupt file is
/// quarantined (renamed aside) and reported as a warning instead of blocking
/// start-up; user-facing error text never includes notification bodies.
pub(crate) fn load_patrol_state(config_dir: &Path) -> (PatrolStateFile, Vec<String>) {
    let path = state_path_for(config_dir);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return (PatrolStateFile::default(), Vec::new());
        }
        Err(err) => {
            return (
                PatrolStateFile::default(),
                vec![format!(
                    "读取巡检状态失败（{}），本次使用空状态：{err}",
                    path.display()
                )],
            );
        }
    };
    match serde_json::from_slice::<PatrolStateFile>(&bytes) {
        Ok(state) => (state, Vec::new()),
        Err(err) => {
            let backup = config_dir.join(format!(
                "{PATROL_STATE_FILE_NAME}.corrupt-{}",
                Ulid::generate()
            ));
            let quarantine = match fs::rename(&path, &backup) {
                Ok(()) => format!("已备份为 {}", backup.display()),
                Err(rename_err) => format!("备份损坏文件失败：{rename_err}"),
            };
            (
                PatrolStateFile::default(),
                vec![format!(
                    "巡检状态文件损坏，已使用空状态（{}）：{err}；{quarantine}",
                    path.display()
                )],
            )
        }
    }
}

/// Persist patrol state atomically (0600 on Unix; it may contain note titles).
pub(crate) fn save_patrol_state(path: &Path, state: &PatrolStateFile) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|err| RuntimeError::new(format!("序列化巡检状态失败：{err}")))?;
    atomic_write(path, &bytes, true)
        .map_err(|err| RuntimeError::io(format!("写入巡检状态失败（{}）", path.display()), &err))
}

// ---------------------------------------------------------------------------
// Scheduling (local wall-clock)
// ---------------------------------------------------------------------------

fn resolve_local(date: NaiveDate, hour: u8, minute: u8) -> DateTime<Local> {
    let Some(naive) = date.and_hms_opt(u32::from(hour), u32::from(minute), 0) else {
        // Invalid rule values are rejected by validate_settings; fall back to
        // midnight rather than panicking if a corrupt state is ever scheduled.
        return Local
            .from_local_datetime(&date.and_hms_opt(0, 0, 0).expect("midnight is valid"))
            .earliest()
            .unwrap_or_else(|| {
                Local.from_utc_datetime(&date.and_hms_opt(0, 0, 0).expect("valid"))
            });
    };
    match Local.from_local_datetime(&naive) {
        LocalResult::Single(value) => value,
        LocalResult::Ambiguous(earliest, _) => earliest,
        LocalResult::None => {
            // Local time falls in a DST gap: run at the first valid local
            // instant after the gap.
            for add_minutes in 1..=180u32 {
                let shifted = naive + ChronoDuration::minutes(i64::from(add_minutes));
                if let Some(value) = Local.from_local_datetime(&shifted).earliest() {
                    return value;
                }
            }
            Local.from_utc_datetime(&naive)
        }
    }
}

/// Next scheduled wall-clock instant for `schedule`.
///
/// * Daily: the next `hour:minute` strictly after the last run (or today's slot
///   when the schedule has never run); if that slot is already in the past the
///   run catches up once and the following slot is the next day.
/// * Interval: `last_run + minutes`; a first-ever observed interval starts
///   counting from `now`, so enabling patrol does not fire immediately.
pub fn next_due_at(
    schedule: &PatrolSchedule,
    last_run_at: Option<DateTime<Utc>>,
    now: DateTime<Local>,
) -> DateTime<Local> {
    match schedule {
        PatrolSchedule::Daily { hour, minute } => {
            let (hour, minute) = (*hour, *minute);
            match last_run_at {
                None => resolve_local(now.date_naive(), hour, minute),
                Some(last_run) => {
                    let last_local = last_run.with_timezone(&Local);
                    let mut date = last_local.date_naive();
                    let mut slot = resolve_local(date, hour, minute);
                    let mut guard = 0;
                    while slot <= last_local && guard < 8 {
                        date = date.succ_opt().unwrap_or(date);
                        slot = resolve_local(date, hour, minute);
                        guard += 1;
                    }
                    slot
                }
            }
        }
        PatrolSchedule::Interval { minutes } => {
            let minutes = i64::from((*minutes).max(1));
            let elapsed = ChronoDuration::minutes(minutes);
            match last_run_at {
                Some(last_run) => last_run.with_timezone(&Local) + elapsed,
                None => now + elapsed,
            }
        }
    }
}

/// True when the schedule is due at `now`. After a run at `now`, the caller
/// records `last_run_at = now`, which guarantees at most one catch-up run even
/// if several days/intervals were missed.
pub fn is_due(
    schedule: &PatrolSchedule,
    last_run_at: Option<DateTime<Utc>>,
    now: DateTime<Local>,
) -> bool {
    now >= next_due_at(schedule, last_run_at, now)
}

// ---------------------------------------------------------------------------
// Finding collection
// ---------------------------------------------------------------------------

/// Collect read-only findings for the enabled scopes using the same doctor
/// report as the CLI (`run_doctor(..., true)`). Markdown is never written.
pub fn collect_findings(note: &NoteService, scope: &PatrolScope) -> Result<Vec<PatrolFinding>> {
    if !(scope.review_expired || scope.link_structure || scope.index_health) {
        return Ok(Vec::new());
    }
    let report = run_doctor(note, true)
        .map_err(|err| RuntimeError::new(format!("巡检读取 vault 诊断信息失败：{err}")))?;
    let vault_root = note.vault_root.clone();
    let lookup = |rel: &str| -> Option<NoteMetadata> {
        note_core::store::load_note_unchecked(&vault_root, rel)
            .ok()
            .and_then(|loaded| loaded.parsed.note.map(|note| note.metadata))
    };
    Ok(findings_from_report(&report, scope, &lookup))
}

fn display_title(meta: Option<&NoteMetadata>, rel: &str) -> String {
    if let Some(meta) = meta
        && !meta.title.trim().is_empty()
    {
        return meta.title.clone();
    }
    let file = rel.rsplit('/').next().unwrap_or(rel);
    file.strip_suffix(".md").unwrap_or(file).to_string()
}

fn issue_kind_label(kind: &str) -> &'static str {
    match kind {
        "broken_link" => "断链",
        "ambiguous_link" => "歧义链接",
        "missing_block" => "缺失块引用",
        "ambiguous_block" => "歧义块引用",
        "missing_heading" => "缺失标题锚点",
        "ambiguous_heading" => "歧义标题锚点",
        "duplicate_block_id" => "重复块 ID",
        "embed_cycle" => "嵌入环",
        "duplicate_id" => "重复笔记 ID",
        "invalid_superseded_by" | "dangling_superseded_by" => "无效 superseded_by",
        "superseded_cycle" => "superseded_by 环",
        "broken_attachment" => "附件断链",
        "attachment_outside_vault" => "附件引用越界",
        "unmanaged" => "未纳管笔记",
        "unreadable_note" => "笔记不可读",
        "orphan_lease" => "孤立租约",
        "trust_invalidated" => "信任失效",
        "index_unavailable" => "索引不可用",
        _ => "诊断问题",
    }
}

fn issue_target(kind: &str) -> crate::settings::NavigationTarget {
    use crate::settings::NavigationTarget;
    match kind {
        "broken_link"
        | "ambiguous_link"
        | "missing_block"
        | "ambiguous_block"
        | "missing_heading"
        | "ambiguous_heading"
        | "duplicate_block_id"
        | "embed_cycle"
        | "duplicate_id"
        | "invalid_superseded_by"
        | "dangling_superseded_by"
        | "superseded_cycle"
        | "broken_attachment"
        | "attachment_outside_vault" => NavigationTarget::BrokenLink,
        "index_unavailable" => NavigationTarget::IndexIssue,
        _ => NavigationTarget::Other,
    }
}

/// Pure classification of a [`DoctorReport`] into scoped, stable-key findings.
/// `lookup` resolves note metadata (for human titles/dates) by vault-relative
/// path and may return `None`; keys only depend on paths/ids/issue kinds, never
/// on titles or transient messages.
pub fn findings_from_report<F>(
    report: &DoctorReport,
    scope: &PatrolScope,
    lookup: &F,
) -> Vec<PatrolFinding>
where
    F: Fn(&str) -> Option<NoteMetadata>,
{
    use crate::settings::NavigationTarget;
    let mut findings: Vec<PatrolFinding> = Vec::new();

    if scope.review_expired {
        for path in &report.review_due_paths {
            let meta = lookup(path);
            let title = display_title(meta.as_ref(), path);
            let detail = match meta.as_ref().and_then(|meta| meta.review_after) {
                Some(date) => format!(
                    "笔记「{title}」已到复核日期（review_after = {date}，评估日 {}）",
                    report.today
                ),
                None => format!("笔记「{title}」已到复核时间（评估日 {}）", report.today),
            };
            findings.push(PatrolFinding {
                key: format!("review_due:{path}"),
                title: format!("待复核：{title}"),
                detail,
                target: NavigationTarget::ReviewDue,
            });
        }
        for path in &report.expired_paths {
            let meta = lookup(path);
            let title = display_title(meta.as_ref(), path);
            let detail = match meta.as_ref().and_then(|meta| meta.expires_at) {
                Some(date) => format!(
                    "笔记「{title}」已过期（expires_at = {date}，评估日 {}）",
                    report.today
                ),
                None => format!("笔记「{title}」已过期（评估日 {}）", report.today),
            };
            findings.push(PatrolFinding {
                key: format!("expired:{path}"),
                title: format!("已过期：{title}"),
                detail,
                target: NavigationTarget::Expired,
            });
        }
        for path in &report.trust_invalidated_paths {
            let meta = lookup(path);
            let title = display_title(meta.as_ref(), path);
            let messages: Vec<&str> = report
                .issues
                .iter()
                .filter(|issue| {
                    issue.kind == "trust_invalidated"
                        && issue.path.as_deref() == Some(path.as_str())
                })
                .map(|issue| issue.message.as_str())
                .collect();
            let detail = if messages.is_empty() {
                format!("笔记「{title}」声明为可信，但信任评审已失效，需要重新评审")
            } else {
                format!("笔记「{title}」：{}", messages.join("；"))
            };
            findings.push(PatrolFinding {
                key: format!("trust_invalidated:{path}"),
                title: format!("信任失效：{title}"),
                detail,
                target: NavigationTarget::Other,
            });
        }
    }

    if scope.index_health {
        let unavailable_messages: Vec<&str> = report
            .issues
            .iter()
            .filter(|issue| issue.kind == "index_unavailable")
            .map(|issue| issue.message.as_str())
            .collect();
        if !report.cache.available || !unavailable_messages.is_empty() {
            let detail = if !unavailable_messages.is_empty() {
                unavailable_messages.join("；")
            } else {
                report
                    .cache
                    .error
                    .clone()
                    .unwrap_or_else(|| "搜索缓存不可用".to_string())
            };
            findings.push(PatrolFinding {
                key: "index:unavailable".to_string(),
                title: "索引不可用".to_string(),
                detail,
                target: NavigationTarget::IndexIssue,
            });
        }
    }

    if scope.link_structure {
        // Group doctor issues by (kind, source path or note id) so one note
        // with several broken links yields one finding with a stable key.
        let mut groups: BTreeMap<(String, String), Vec<&DoctorIssue>> = BTreeMap::new();
        for issue in &report.issues {
            if matches!(
                issue.kind.as_str(),
                "index_unavailable" | "trust_invalidated"
            ) {
                continue;
            }
            let anchor = match (&issue.path, &issue.id) {
                (Some(path), _) => format!("path:{path}"),
                (None, Some(id)) => format!("id:{id}"),
                (None, None) => "global".to_string(),
            };
            groups
                .entry((issue.kind.clone(), anchor))
                .or_default()
                .push(issue);
        }
        for ((kind, anchor), issues) in groups {
            let first = issues[0];
            let subject = match (&first.path, &first.id) {
                (Some(path), _) => display_title(lookup(path).as_ref(), path),
                (None, Some(id)) => id.clone(),
                (None, None) => String::new(),
            };
            let label = issue_kind_label(&kind);
            let title = if subject.is_empty() {
                label.to_string()
            } else {
                format!("{label}：{subject}")
            };
            let detail = if issues.len() == 1 {
                first.message.clone()
            } else {
                issues
                    .iter()
                    .map(|issue| issue.message.as_str())
                    .collect::<Vec<_>>()
                    .join("；")
            };
            findings.push(PatrolFinding {
                key: format!("issue:{kind}:{anchor}"),
                title,
                detail,
                target: issue_target(&kind),
            });
        }
    }

    findings.sort_by(|left, right| left.key.cmp(&right.key));
    findings.dedup_by(|left, right| left.key == right.key);
    findings
}

fn summarize(total: usize, new_findings: usize) -> String {
    if total == 0 {
        "巡检完成：未发现问题。".to_string()
    } else if new_findings == 0 {
        format!("巡检完成：共发现 {total} 个问题，均为已通知过的问题。")
    } else {
        format!("巡检完成：共发现 {total} 个问题，其中新增 {new_findings} 个。")
    }
}

// ---------------------------------------------------------------------------
// Patrol run engine
// ---------------------------------------------------------------------------

/// Run one patrol cycle: collect findings, dedupe by key, optionally create an
/// in-app notification and send a system notification, then persist state.
/// Acquires `shared.run_lock` itself, so manual runs and the scheduler are
/// serialized.
pub(crate) fn run_patrol_cycle(
    shared: &Arc<RuntimeShared>,
    note: &NoteService,
    notifier: &dyn SystemNotifier,
) -> Result<PatrolRun> {
    let _run_guard = shared
        .run_lock
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());

    let (config, notified) = {
        let state = shared.lock_state();
        (state.patrol.clone(), state.notified_keys.clone())
    };

    let started_at = note.now();
    let findings = match collect_findings(note, &config.scope) {
        Ok(findings) => findings,
        Err(err) => {
            shared.push_event(RuntimeEvent::Error {
                source: "patrol".into(),
                message: err.to_string(),
            });
            return Err(err);
        }
    };
    let finished_at = note.now();

    let new_findings_count = findings
        .iter()
        .filter(|finding| !notified.contains(&finding.key))
        .count();
    let total_findings = findings.len();
    let current_keys: BTreeSet<String> =
        findings.iter().map(|finding| finding.key.clone()).collect();
    let summary = summarize(total_findings, new_findings_count);
    let target = findings
        .iter()
        .find(|finding| !notified.contains(&finding.key))
        .map(|finding| finding.target)
        .unwrap_or(crate::settings::NavigationTarget::Other);

    let mut notification_body = summary.clone();
    if config.include_titles && new_findings_count > 0 {
        let new_titles: Vec<&str> = findings
            .iter()
            .filter(|finding| !notified.contains(&finding.key))
            .take(MAX_TITLES_IN_NOTIFICATION)
            .map(|finding| finding.title.as_str())
            .collect();
        if !new_titles.is_empty() {
            notification_body.push('\n');
            notification_body.push_str(&new_titles.join("；"));
            if new_findings_count > new_titles.len() {
                notification_body.push_str(&format!("；等共 {new_findings_count} 项"));
            }
        }
    }

    let should_notify = new_findings_count > 0;
    let mut run = PatrolRun {
        id: Ulid::generate().to_string(),
        started_at,
        finished_at,
        findings,
        new_findings: new_findings_count,
        total_findings,
        summary,
        notified_system: false,
        system_notification_error: None,
    };

    // System notification: only when there is something new and the user opted
    // in; paused suppresses only the system notification.
    let mut system_error: Option<String> = None;
    if should_notify && config.system_notifications && !config.paused {
        match notifier.notify(SYSTEM_NOTIFICATION_TITLE, &notification_body) {
            Ok(()) => run.notified_system = true,
            Err(message) => {
                run.system_notification_error = Some(message.clone());
                system_error = Some(message);
            }
        }
    }

    let in_app_title = format!("巡检发现 {new_findings_count} 个新问题");
    let mut added_notification: Option<InAppNotification> = None;

    {
        let mut state = shared.lock_state();
        // Base notification list on the current one (mark_read may have run
        // while doctor/notifier were executing).
        let mut notifications = state.notifications.clone();
        if should_notify && config.in_app_notifications {
            let notification = InAppNotification {
                id: Ulid::generate().to_string(),
                created_at: finished_at,
                title: in_app_title,
                body: notification_body.clone(),
                read: false,
                target,
            };
            notifications.insert(0, notification.clone());
            if notifications.len() > MAX_NOTIFICATIONS {
                notifications.truncate(MAX_NOTIFICATIONS);
            }
            added_notification = Some(notification);
        }
        // Scheduling uses the real wall clock (the scheduler compares against
        // Local::now()); `finished_at`/`started_at` follow the service clock.
        let schedule_mark = Utc::now();
        let state_file = PatrolStateFile {
            notified_keys: current_keys.iter().cloned().collect(),
            last_run_at: Some(schedule_mark),
            recent_run: Some(run.clone()),
            notifications: notifications.clone(),
        };
        if let Err(err) = save_patrol_state(&state.state_path, &state_file) {
            drop(state);
            shared.push_event(RuntimeEvent::Error {
                source: "patrol".into(),
                message: err.to_string(),
            });
            return Err(err);
        }
        state.notified_keys = current_keys;
        state.last_run_at = Some(schedule_mark);
        state.recent_run = Some(run.clone());
        state.notifications = notifications;
        state
            .events
            .push(RuntimeEvent::PatrolCompleted(run.clone()));
        if let Some(notification) = &added_notification {
            state
                .events
                .push(RuntimeEvent::NotificationAdded(notification.clone()));
        }
        if let Some(message) = system_error {
            state.events.push(RuntimeEvent::Error {
                source: "notifier".into(),
                message,
            });
        }
    }

    Ok(run)
}

/// Spawn the patrol scheduler thread. It polls the shared settings state,
/// waits on the condvar for changes (bounded wait so wall-clock jumps and sleep
/// catch-up are noticed) and runs at most one catch-up patrol when due.
pub(crate) fn spawn_scheduler(
    shared: Arc<RuntimeShared>,
    note: NoteService,
    notifier: Arc<dyn SystemNotifier>,
    stop: Arc<AtomicBool>,
) -> std::io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("note-runtime-patrol".to_string())
        .spawn(move || scheduler_loop(shared, note, notifier, stop))
}

fn scheduler_loop(
    shared: Arc<RuntimeShared>,
    note: NoteService,
    notifier: Arc<dyn SystemNotifier>,
    stop: Arc<AtomicBool>,
) {
    while !stop.load(Ordering::SeqCst) {
        let mut state = shared.lock_state();
        // "Run now" requests are handled on this scheduler thread and are
        // honored even when scheduled patrol is disabled. Taking the flag
        // before running merges duplicates that arrived while waiting; a
        // request arriving during the run sets it again for one follow-up run.
        if std::mem::take(&mut state.manual_patrol_request) {
            drop(state);
            if stop.load(Ordering::SeqCst) {
                break;
            }
            // Errors are already queued as RuntimeEvent::Error by
            // run_patrol_cycle; an explicit request does not move the
            // schedule's backoff timestamp.
            let _ = run_patrol_cycle(&shared, &note, notifier.as_ref());
            continue;
        }
        if !state.patrol.enabled {
            let _ = shared.wake.wait_timeout(state, Duration::from_millis(500));
            continue;
        }
        let schedule = state.patrol.schedule.clone();
        if crate::settings::validate_schedule(&schedule).is_err() {
            // A hand-edited settings file can contain an invalid time; do not
            // spin or run at a bogus instant. Settings updates re-validate.
            let _ = shared.wake.wait_timeout(state, Duration::from_millis(500));
            continue;
        }
        let last_run = state.last_run_at;
        let now = Local::now();
        if is_due(&schedule, last_run, now) {
            drop(state);
            if stop.load(Ordering::SeqCst) {
                break;
            }
            if run_patrol_cycle(&shared, &note, notifier.as_ref()).is_err() {
                // Back off so a failing patrol does not retry in a hot loop.
                // The error has already been queued as a RuntimeEvent::Error.
                let mut state = shared.lock_state();
                state.last_run_at = Some(Utc::now());
                let snapshot = state.snapshot_file();
                let path = state.state_path.clone();
                drop(state);
                let _ = save_patrol_state(&path, &snapshot);
            }
            continue;
        }
        // First observation of an enabled interval schedule: anchor the
        // interval at "now" (persisted so restarts keep counting from it).
        if matches!(state.patrol.schedule, PatrolSchedule::Interval { .. })
            && state.last_run_at.is_none()
        {
            state.last_run_at = Some(Utc::now());
            let snapshot = state.snapshot_file();
            let path = state.state_path.clone();
            drop(state);
            let _ = save_patrol_state(&path, &snapshot);
            continue;
        }
        let due = next_due_at(&schedule, last_run, now);
        let until_due = due
            .signed_duration_since(now)
            .to_std()
            .unwrap_or(Duration::ZERO);
        let wait = until_due
            .min(Duration::from_millis(500))
            .max(Duration::from_millis(10));
        let _ = shared.wake.wait_timeout(state, wait);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::NavigationTarget;
    use note_core::doctor::{DoctorCacheStatus, DoctorSummary};
    use note_core::model::NoteStatus;

    fn local(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(year, month, day, hour, minute, 0)
            .single()
            .expect("unambiguous local time")
    }

    #[test]
    fn daily_schedule_fires_at_wall_clock_and_catches_up_once() {
        let schedule = PatrolSchedule::Daily { hour: 9, minute: 0 };
        assert!(!is_due(&schedule, None, local(2026, 3, 14, 8, 59)));
        assert!(is_due(&schedule, None, local(2026, 3, 14, 9, 0)));
        assert!(is_due(&schedule, None, local(2026, 3, 14, 15, 0)));

        let last = Some(local(2026, 3, 10, 9, 5).with_timezone(&Utc));
        // Same day 09:00 already passed before the last run; next is tomorrow.
        assert!(!is_due(&schedule, last, local(2026, 3, 10, 12, 0)));
        assert!(!is_due(&schedule, last, local(2026, 3, 11, 8, 59)));
        assert!(is_due(&schedule, last, local(2026, 3, 11, 9, 1)));

        // Several days missed: one catch-up is due; after recording a run at
        // "now" the next slot is tomorrow and nothing else is due today.
        let now = local(2026, 3, 14, 10, 0);
        assert!(is_due(&schedule, last, now));
        let after = Some(now.with_timezone(&Utc));
        assert!(!is_due(&schedule, after, now));
        assert_eq!(next_due_at(&schedule, after, now), local(2026, 3, 15, 9, 0));
        assert_eq!(
            next_due_at(&schedule, last, now),
            local(2026, 3, 11, 9, 0),
            "next due stays at the first missed slot; only one catch-up run happens"
        );
    }

    #[test]
    fn interval_schedule_baseline_and_catch_up() {
        let schedule = PatrolSchedule::Interval { minutes: 30 };
        let now = local(2026, 3, 14, 10, 0);
        // A brand-new interval schedule starts counting from now.
        assert!(!is_due(&schedule, None, now));
        assert_eq!(
            next_due_at(&schedule, None, now),
            local(2026, 3, 14, 10, 30)
        );
        // Without an armed baseline `last_run = None` always means "starts
        // counting from now"; the scheduler persists the baseline (recorded as
        // `last_run_at`) on first observation. With that baseline, 10:30 is due.
        assert!(!is_due(&schedule, None, local(2026, 3, 14, 10, 45)));
        let armed = Some(local(2026, 3, 14, 10, 0).with_timezone(&Utc));
        assert!(!is_due(&schedule, armed, local(2026, 3, 14, 10, 29)));
        assert!(is_due(&schedule, armed, local(2026, 3, 14, 10, 30)));

        let last = Some(local(2026, 3, 14, 9, 0).with_timezone(&Utc));
        assert!(!is_due(&schedule, last, local(2026, 3, 14, 9, 29)));
        assert!(is_due(&schedule, last, local(2026, 3, 14, 9, 30)));
        // Long sleep / closed app: due exactly once, then re-based on run time.
        let late = local(2026, 3, 14, 15, 0);
        assert!(is_due(&schedule, last, late));
        let after = Some(late.with_timezone(&Utc));
        assert!(!is_due(&schedule, after, late));
        assert!(is_due(&schedule, after, local(2026, 3, 14, 15, 30)));
    }

    #[test]
    fn checked_in_schedule_is_due_after_manual_run_time() {
        // A manual run before the daily slot must not suppress today's slot.
        let schedule = PatrolSchedule::Daily { hour: 9, minute: 0 };
        let manual = Some(local(2026, 3, 14, 8, 0).with_timezone(&Utc));
        assert!(!is_due(&schedule, manual, local(2026, 3, 14, 8, 30)));
        assert!(is_due(&schedule, manual, local(2026, 3, 14, 9, 0)));

        // A manual run after the daily slot already happened schedules tomorrow.
        let manual = Some(local(2026, 3, 14, 9, 3).with_timezone(&Utc));
        assert!(!is_due(&schedule, manual, local(2026, 3, 14, 23, 0)));
        assert!(is_due(&schedule, manual, local(2026, 3, 15, 9, 0)));
    }

    fn sample_report() -> DoctorReport {
        let today = NaiveDate::from_ymd_opt(2026, 3, 14).unwrap();
        let issue = |kind: &str, path: Option<&str>, id: Option<&str>, message: &str| DoctorIssue {
            kind: kind.to_string(),
            path: path.map(ToOwned::to_owned),
            id: id.map(ToOwned::to_owned),
            message: message.to_string(),
        };
        DoctorReport {
            today,
            vault: "vault".to_string(),
            strict_hash: true,
            cache: DoctorCacheStatus {
                available: true,
                cache_dir: "cache".to_string(),
                generation: Some("g1".to_string()),
                documents: Some(2),
                manifest_entries: Some(2),
                format_version: "1".to_string(),
                error: None,
            },
            summary: DoctorSummary::default(),
            issues: vec![
                issue(
                    "broken_link",
                    Some("notes/a.md"),
                    None,
                    "broken link at line 3",
                ),
                issue(
                    "broken_link",
                    Some("notes/a.md"),
                    None,
                    "broken link at line 7",
                ),
                issue(
                    "duplicate_id",
                    None,
                    Some("NOTE1"),
                    "id NOTE1 is used by 2 notes",
                ),
                issue("index_unavailable", None, None, "search cache unavailable"),
                issue(
                    "trust_invalidated",
                    Some("notes/c.md"),
                    Some("NOTE3"),
                    "declared trusted but invalidated",
                ),
                issue("unmanaged", Some("notes/d.md"), None, "note is not managed"),
            ],
            unverified_paths: vec![],
            review_due_paths: vec!["notes/a.md".to_string()],
            expired_paths: vec!["notes/b.md".to_string()],
            inactive_paths: vec![],
            untrusted_paths: vec![],
            trust_invalidated_paths: vec!["notes/c.md".to_string()],
            active_leases: vec![],
        }
    }

    fn sample_lookup(path: &str) -> Option<NoteMetadata> {
        let now = Utc::now();
        match path {
            "notes/a.md" => {
                let mut meta = NoteMetadata::new("NOTE1".into(), "标题A".into(), now);
                meta.review_after = NaiveDate::from_ymd_opt(2026, 3, 1);
                Some(meta)
            }
            "notes/b.md" => {
                let mut meta = NoteMetadata::new("NOTE2".into(), "标题B".into(), now);
                meta.expires_at = NaiveDate::from_ymd_opt(2026, 3, 10);
                Some(meta)
            }
            "notes/c.md" => Some(NoteMetadata::new("NOTE3".into(), "标题C".into(), now)),
            _ => None,
        }
    }

    fn all_scope() -> PatrolScope {
        PatrolScope::default()
    }

    #[test]
    fn findings_are_grouped_scoped_and_keyed_stably() {
        let report = sample_report();
        let findings = findings_from_report(&report, &all_scope(), &sample_lookup);

        let keys: Vec<&str> = findings
            .iter()
            .map(|finding| finding.key.as_str())
            .collect();
        assert_eq!(
            keys,
            vec![
                "expired:notes/b.md",
                "index:unavailable",
                "issue:broken_link:path:notes/a.md",
                "issue:duplicate_id:id:NOTE1",
                "issue:unmanaged:path:notes/d.md",
                "review_due:notes/a.md",
                "trust_invalidated:notes/c.md",
            ]
        );
        // Sorted by key for deterministic runs.
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);

        let broken = findings
            .iter()
            .find(|finding| finding.key == "issue:broken_link:path:notes/a.md")
            .unwrap();
        assert_eq!(broken.title, "断链：标题A");
        assert_eq!(broken.target, NavigationTarget::BrokenLink);
        assert!(broken.detail.contains("broken link at line 3"));
        assert!(broken.detail.contains("broken link at line 7"));

        let review = findings
            .iter()
            .find(|finding| finding.key == "review_due:notes/a.md")
            .unwrap();
        assert_eq!(review.title, "待复核：标题A");
        assert_eq!(review.target, NavigationTarget::ReviewDue);
        assert!(review.detail.contains("2026-03-01"), "{}", review.detail);

        let expired = findings
            .iter()
            .find(|finding| finding.key == "expired:notes/b.md")
            .unwrap();
        assert_eq!(expired.title, "已过期：标题B");
        assert_eq!(expired.target, NavigationTarget::Expired);
        assert!(expired.detail.contains("2026-03-10"), "{}", expired.detail);

        let index = findings
            .iter()
            .find(|finding| finding.key == "index:unavailable")
            .unwrap();
        assert_eq!(index.target, NavigationTarget::IndexIssue);
        assert_eq!(index.title, "索引不可用");
        assert!(index.detail.contains("search cache unavailable"));

        let duplicate = findings
            .iter()
            .find(|finding| finding.key == "issue:duplicate_id:id:NOTE1")
            .unwrap();
        assert_eq!(duplicate.title, "重复笔记 ID：NOTE1");
        assert_eq!(duplicate.target, NavigationTarget::BrokenLink);

        let trust = findings
            .iter()
            .find(|finding| finding.key == "trust_invalidated:notes/c.md")
            .unwrap();
        assert_eq!(trust.title, "信任失效：标题C");
        assert_eq!(trust.target, NavigationTarget::Other);

        // Keys do not depend on note titles or message text.
        let renamed = |path: &str| {
            let mut meta = sample_lookup(path)?;
            meta.title = "另一个标题".into();
            Some(meta)
        };
        let renamed_findings = findings_from_report(&report, &all_scope(), &renamed);
        let renamed_keys: Vec<&str> = renamed_findings
            .iter()
            .map(|finding| finding.key.as_str())
            .collect();
        assert_eq!(keys, renamed_keys);
    }

    #[test]
    fn scope_switches_drop_only_their_categories() {
        let report = sample_report();

        let review_only = PatrolScope {
            review_expired: true,
            link_structure: false,
            index_health: false,
        };
        let keys: Vec<String> = findings_from_report(&report, &review_only, &sample_lookup)
            .into_iter()
            .map(|finding| finding.key)
            .collect();
        assert_eq!(
            keys,
            vec![
                "expired:notes/b.md",
                "review_due:notes/a.md",
                "trust_invalidated:notes/c.md"
            ]
        );

        let links_only = PatrolScope {
            review_expired: false,
            link_structure: true,
            index_health: false,
        };
        let keys: Vec<String> = findings_from_report(&report, &links_only, &sample_lookup)
            .into_iter()
            .map(|finding| finding.key)
            .collect();
        assert_eq!(
            keys,
            vec![
                "issue:broken_link:path:notes/a.md",
                "issue:duplicate_id:id:NOTE1",
                "issue:unmanaged:path:notes/d.md"
            ]
        );

        let index_only = PatrolScope {
            review_expired: false,
            link_structure: false,
            index_health: true,
        };
        let keys: Vec<String> = findings_from_report(&report, &index_only, &sample_lookup)
            .into_iter()
            .map(|finding| finding.key)
            .collect();
        assert_eq!(keys, vec!["index:unavailable"]);

        let none = PatrolScope {
            review_expired: false,
            link_structure: false,
            index_health: false,
        };
        assert!(findings_from_report(&report, &none, &sample_lookup).is_empty());
    }

    #[test]
    fn unavailable_cache_without_issue_still_reports_index_health() {
        let mut report = sample_report();
        report.cache.available = false;
        report.cache.error = Some("cannot open cache".into());
        report
            .issues
            .retain(|issue| issue.kind != "index_unavailable");
        let index_only = PatrolScope {
            review_expired: false,
            link_structure: false,
            index_health: true,
        };
        let findings = findings_from_report(&report, &index_only, &sample_lookup);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].key, "index:unavailable");
        assert!(findings[0].detail.contains("cannot open cache"));
    }

    #[test]
    fn summaries_contain_counts_only() {
        assert_eq!(summarize(0, 0), "巡检完成：未发现问题。");
        assert_eq!(
            summarize(3, 2),
            "巡检完成：共发现 3 个问题，其中新增 2 个。"
        );
        assert_eq!(
            summarize(3, 0),
            "巡检完成：共发现 3 个问题，均为已通知过的问题。"
        );
    }

    #[test]
    fn state_file_roundtrip_and_corrupt_quarantine() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(PATROL_STATE_FILE_NAME);
        let state = PatrolStateFile {
            notified_keys: vec!["a".into(), "b".into()],
            last_run_at: Some(Utc::now()),
            recent_run: None,
            notifications: vec![InAppNotification {
                id: "n1".into(),
                created_at: Utc::now(),
                title: "t".into(),
                body: "b".into(),
                read: false,
                target: NavigationTarget::IndexIssue,
            }],
        };
        save_patrol_state(&path, &state).unwrap();
        let (loaded, warnings) = load_patrol_state(dir.path());
        assert!(warnings.is_empty());
        assert_eq!(loaded.notified_keys, state.notified_keys);
        assert_eq!(loaded.notifications, state.notifications);

        fs::write(&path, b"{ this is not json").unwrap();
        let (loaded, warnings) = load_patrol_state(dir.path());
        assert!(loaded.notified_keys.is_empty());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("巡检状态文件损坏"), "{warnings:?}");
        let backups: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("patrol-state.json.corrupt-")
            })
            .collect();
        assert_eq!(backups.len(), 1);
    }

    #[test]
    fn note_status_is_imported_for_metadata_construction() {
        // Keeps NoteStatus import used on all platforms even if the compiler
        // warns about unused imports in future refactors.
        let meta = NoteMetadata::new("id".into(), "title".into(), Utc::now());
        assert_eq!(meta.status, NoteStatus::Active);
    }
}
