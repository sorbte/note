//! `note-runtime` — M4 desktop background services for `note-desktop`.
//!
//! The crate is UI-agnostic so it can be exercised without a window:
//! local desktop settings, embedded MCP HTTP hosting, recursive vault watching
//! with debounce, login autostart, read-only patrol scheduling with dedupe and
//! notifications, and safe single-note HTML export.
//!
//! Everything user-specific (settings, bearer tokens, TLS paths, patrol dedupe
//! state, notification center) is stored in [`RuntimePaths::config_dir`], never
//! in the vault. Patrol only reads Markdown.

pub mod autostart;
mod error;
pub mod export;
pub mod http_host;
pub mod notifier;
pub mod patrol;
pub mod settings;
pub mod watcher;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use note_core::NoteService;
use ulid::Ulid;

use crate::autostart::{AutostartBackend, SystemAutostart};
use crate::http_host::{HttpHost, HttpLaunchSpec};
use crate::notifier::{DesktopNotifier, SystemNotifier};
use crate::patrol::{PatrolRuntimeConfig, RuntimeShared, load_patrol_state, save_patrol_state};
use crate::settings::{load_settings, save_settings, validate_settings};

pub use crate::error::{Result, RuntimeError};
pub use crate::export::{export_note_html, export_note_html_path, render_html};
pub use crate::http_host::HttpRuntimeStatus;
pub use crate::patrol::{InAppNotification, PatrolFinding, PatrolRun, findings_from_report};
pub use crate::settings::{
    BackgroundSettings, DesktopSettings, HttpSettings, NavigationTarget, PatrolSchedule,
    PatrolScope, PatrolSettings, RuntimePaths, UiSettings,
};

/// Events emitted by background services and delivered by
/// [`DesktopRuntime::poll_events`].
#[derive(Clone, Debug)]
pub enum RuntimeEvent {
    /// Something in the vault changed (debounced). GUI should refresh/reconcile.
    VaultChanged,
    /// HTTP service started, failed, moved or stopped.
    HttpStatusChanged(HttpRuntimeStatus),
    /// A patrol run finished (manual or scheduled).
    PatrolCompleted(PatrolRun),
    /// A new in-app notification was added to the notification center.
    NotificationAdded(InAppNotification),
    /// Non-fatal background error (watcher, notifier, autostart, patrol, HTTP).
    Error { source: String, message: String },
}

/// Generate an unguessable bearer token. Four independent ULIDs contribute
/// 320 bits of randomness; the token is never logged by the runtime.
pub fn generate_bearer_token() -> String {
    let mut token = String::from("note_");
    for _ in 0..4 {
        token.push_str(&Ulid::generate().to_string().to_ascii_lowercase());
    }
    token
}

/// Fallback used only if the current executable path cannot be resolved; any
/// attempt to toggle autostart then reports a readable error.
struct UnavailableAutostart {
    message: String,
}

impl AutostartBackend for UnavailableAutostart {
    fn set_enabled(&self, _enabled: bool) -> std::result::Result<(), String> {
        Err(self.message.clone())
    }

    fn is_enabled(&self) -> std::result::Result<bool, String> {
        Err(self.message.clone())
    }
}

/// Facade tying the M4 background services together for the desktop GUI.
pub struct DesktopRuntime {
    note: NoteService,
    paths: RuntimePaths,
    settings: DesktopSettings,
    /// Raw TOML document (including unknown keys) kept in sync with the file.
    settings_raw: toml::Table,
    http: HttpHost,
    autostart: Arc<dyn AutostartBackend>,
    notifier: Arc<dyn SystemNotifier>,
    shared: Arc<RuntimeShared>,
    scheduler: Option<JoinHandle<()>>,
    scheduler_stop: Arc<AtomicBool>,
    watcher: Option<watcher::WatcherHandle>,
    /// Mirror of `shared.recent_run`, synced by `poll_events` and mutations.
    recent: Option<PatrolRun>,
    /// Mirror of `shared.notifications` (newest first).
    notifications: Vec<InAppNotification>,
    shut_down: bool,
}

impl DesktopRuntime {
    /// Load local desktop settings and start background services: HTTP (when
    /// enabled), autostart repair (when enabled), vault watcher and patrol
    /// scheduler. HTTP start failures are captured in `http_status()` and do
    /// not prevent the runtime from starting.
    ///
    /// The real autostart backend registers the current executable with
    /// `--hidden --vault <vault> --cache-dir <cache root> --config-dir
    /// <config_dir>` (all absolute) so a login launch reopens this vault, cache
    /// and local settings instead of the defaults.
    pub fn new(note: NoteService, paths: RuntimePaths) -> Result<Self> {
        let autostart: Arc<dyn AutostartBackend> =
            match SystemAutostart::for_note_runtime(&note, &paths) {
                Ok(backend) => Arc::new(backend),
                Err(message) => Arc::new(UnavailableAutostart { message }),
            };
        let notifier: Arc<dyn SystemNotifier> = Arc::new(DesktopNotifier::new());
        Self::with_backends(note, paths, notifier, autostart)
    }

    /// Construct a runtime with injected notifier/autostart backends. Used by
    /// tests (and embedders) so no real desktop notification or login item is
    /// touched.
    pub fn with_backends(
        note: NoteService,
        paths: RuntimePaths,
        notifier: Arc<dyn SystemNotifier>,
        autostart: Arc<dyn AutostartBackend>,
    ) -> Result<Self> {
        let (settings, settings_raw) = load_settings(&paths.config_dir)?;
        let (state_file, state_warnings) = load_patrol_state(&paths.config_dir);
        let shared = RuntimeShared::new(
            PatrolRuntimeConfig::from_background(&settings.background),
            &state_file,
            paths.patrol_state_path(),
        );
        for warning in state_warnings {
            shared.push_event(RuntimeEvent::Error {
                source: "patrol_state".into(),
                message: warning,
            });
        }
        if let Err(err) = validate_settings(&settings) {
            // Persisted settings may have been hand-edited into an invalid
            // state; keep starting so the GUI can surface the problem and let
            // the user fix it, but record the diagnostic.
            shared.push_event(RuntimeEvent::Error {
                source: "settings".into(),
                message: err.to_string(),
            });
        }

        let mut http = HttpHost::new();
        if settings.http.enabled {
            let _ = http.start(&note, &settings.http);
            shared.push_event(RuntimeEvent::HttpStatusChanged(http.status().clone()));
        }

        if settings.background.autostart
            && let Err(message) = autostart.set_enabled(true)
        {
            shared.push_event(RuntimeEvent::Error {
                source: "autostart".into(),
                message: format!("应用开机自启设置失败：{message}"),
            });
        }

        let watcher = {
            let sink = Arc::clone(&shared);
            match watcher::spawn_watcher(
                &note.vault_root,
                &note.cache_dir,
                watcher::DEFAULT_DEBOUNCE,
                move |event| sink.push_event(event),
            ) {
                Ok(handle) => Some(handle),
                Err(err) => {
                    shared.push_event(RuntimeEvent::Error {
                        source: "watcher".into(),
                        message: err.to_string(),
                    });
                    None
                }
            }
        };

        let scheduler_stop = Arc::new(AtomicBool::new(false));
        let scheduler = match patrol::spawn_scheduler(
            Arc::clone(&shared),
            note.clone(),
            Arc::clone(&notifier),
            Arc::clone(&scheduler_stop),
        ) {
            Ok(join) => Some(join),
            Err(err) => {
                shared.push_event(RuntimeEvent::Error {
                    source: "patrol".into(),
                    message: format!("启动巡检调度线程失败：{err}"),
                });
                None
            }
        };

        let (recent, notifications) = {
            let state = shared.lock_state();
            (state.recent_run.clone(), state.notifications.clone())
        };

        Ok(Self {
            note,
            paths,
            settings,
            settings_raw,
            http,
            autostart,
            notifier,
            shared,
            scheduler,
            scheduler_stop,
            watcher,
            recent,
            notifications,
            shut_down: false,
        })
    }

    pub fn note(&self) -> &NoteService {
        &self.note
    }

    pub fn paths(&self) -> &RuntimePaths {
        &self.paths
    }

    pub fn settings(&self) -> &DesktopSettings {
        &self.settings
    }

    /// Validate settings (also available as [`validate_settings`]).
    pub fn validate_settings(settings: &DesktopSettings) -> Result<()> {
        validate_settings(settings)
    }

    /// Validate, persist, then apply new settings atomically: HTTP is
    /// started/stopped/restarted as needed, autostart is only touched when its
    /// value changes, and patrol scheduling picks up the new configuration.
    /// On any failure the previous settings, autostart state and HTTP service
    /// are restored (the returned error explains any rollback failure).
    pub fn update_settings(&mut self, settings: DesktopSettings) -> Result<DesktopSettings> {
        if self.shut_down {
            return Err(RuntimeError::new("运行时已关闭，无法更新设置"));
        }
        validate_settings(&settings)?;
        let old = self.settings.clone();
        let autostart_changed = settings.background.autostart != old.background.autostart;
        let http_spec_changed = HttpLaunchSpec::from_settings(&settings.http)
            != HttpLaunchSpec::from_settings(&old.http);
        let prev_http_status = self.http.status().clone();

        // 1. Autostart has external side effects; apply it first so a failure
        //    leaves everything untouched. It is rolled back if later steps fail.
        if autostart_changed
            && let Err(message) = self.autostart.set_enabled(settings.background.autostart)
        {
            return Err(RuntimeError::new(format!(
                "{}开机自启失败：{message}",
                if settings.background.autostart {
                    "启用"
                } else {
                    "取消"
                }
            )));
        }

        // 2. Persist atomically before applying the network service.
        if let Err(err) = save_settings(&self.paths.config_dir, &mut self.settings_raw, &settings) {
            self.rollback_autostart(&old, autostart_changed);
            return Err(err);
        }

        // 3. Apply HTTP: stop, start, restart or leave running as appropriate.
        let http_result: Result<()> = if !settings.http.enabled {
            self.http.stop();
            Ok(())
        } else if !http_spec_changed && self.http.is_running() {
            Ok(())
        } else {
            // Stop the old service first: a restart on the same port must have
            // released the listener, and a failed start must leave nothing
            // half-started behind.
            self.http.stop();
            self.http.start(&self.note, &settings.http).map(|_| ())
        };

        if let Err(err) = http_result {
            let failure_message = err.to_string();
            // Roll back the persisted settings to the previous values.
            let mut rollback_raw = self.settings_raw.clone();
            let persist_rollback = save_settings(&self.paths.config_dir, &mut rollback_raw, &old);
            self.settings_raw = rollback_raw;
            // Restore the previous HTTP service. If the previous spec is the
            // one that just failed to start, retrying it would fail again; the
            // status already carries that failure.
            let same_spec = HttpLaunchSpec::from_settings(&old.http)
                == HttpLaunchSpec::from_settings(&settings.http);
            let restore_result = if old.http.enabled && same_spec {
                Ok(())
            } else if old.http.enabled {
                self.http.stop();
                self.http.start(&self.note, &old.http).map(|_| ())
            } else {
                self.http.stop();
                // Keep the failure readable in status while rolled back to a
                // stopped configuration (the GUI shows the error until retry).
                self.http.mark_failed(failure_message.clone());
                Ok(())
            };
            self.rollback_autostart(&old, autostart_changed);

            let mut message = failure_message.clone();
            if let Err(rollback_err) = persist_rollback {
                message.push_str(&format!("；回滚本机设置文件失败：{rollback_err}"));
            }
            if let Err(restore_err) = restore_result {
                message.push_str(&format!("；恢复原 HTTP 服务失败：{restore_err}"));
            }
            self.shared.push_event(RuntimeEvent::Error {
                source: "http".into(),
                message: failure_message,
            });
            // Always report the resulting (rolled-back or failed) HTTP status.
            self.shared
                .push_event(RuntimeEvent::HttpStatusChanged(self.http.status().clone()));
            return Err(RuntimeError::new(message));
        }

        // 4. Apply patrol configuration to the shared scheduler state.
        {
            let mut state = self.shared.lock_state();
            state.patrol = PatrolRuntimeConfig::from_background(&settings.background);
        }
        self.shared.wake.notify_all();
        self.settings = settings.clone();

        if self.http.status() != &prev_http_status {
            self.shared
                .push_event(RuntimeEvent::HttpStatusChanged(self.http.status().clone()));
        }
        Ok(settings)
    }

    fn rollback_autostart(&self, old: &DesktopSettings, autostart_changed: bool) {
        if !autostart_changed {
            return;
        }
        if let Err(message) = self.autostart.set_enabled(old.background.autostart) {
            self.shared.push_event(RuntimeEvent::Error {
                source: "autostart".into(),
                message: format!("回滚开机自启状态失败：{message}"),
            });
        }
    }

    pub fn http_status(&self) -> HttpRuntimeStatus {
        self.http.status().clone()
    }

    /// Drain queued background events. Also refreshes `recent_patrol()` and
    /// `notifications()` from the shared patrol state.
    pub fn poll_events(&mut self) -> Vec<RuntimeEvent> {
        let events = {
            let mut state = self.shared.lock_state();
            std::mem::take(&mut state.events)
        };
        self.sync_mirrors();
        events
    }

    /// Run a patrol immediately on the calling thread and return its result.
    /// This blocks for the whole scan (doctor + notification + persistence);
    /// GUI event loops should use [`DesktopRuntime::request_patrol_now`] instead
    /// and consume [`RuntimeEvent::PatrolCompleted`] from `poll_events`.
    /// Serialized with the background scheduler via the shared run lock.
    pub fn run_patrol_now(&mut self) -> Result<PatrolRun> {
        if self.shut_down {
            return Err(RuntimeError::new("运行时已关闭，无法运行巡检"));
        }
        let result = patrol::run_patrol_cycle(&self.shared, &self.note, self.notifier.as_ref());
        self.sync_mirrors();
        result
    }

    /// Request an immediate patrol from the background scheduler thread and
    /// return right away without scanning the vault on the calling thread.
    /// Works even when scheduled patrol is disabled (`patrol.enabled = false`).
    ///
    /// The always-running scheduler executes one serialized patrol per pending
    /// request (duplicate requests merge into one flag; a request arriving
    /// during a run is honored by one follow-up run) using the same
    /// dedupe/notification/persistence path as scheduled runs. Progress and
    /// results are observed through `poll_events` (`PatrolCompleted`,
    /// `NotificationAdded`, `Error`), `recent_patrol()` and `notifications()`.
    /// Returns an error when the runtime has been shut down.
    pub fn request_patrol_now(&mut self) -> Result<()> {
        if self.shut_down {
            return Err(RuntimeError::new("运行时已关闭，无法请求巡检"));
        }
        self.shared.request_patrol();
        Ok(())
    }

    pub fn recent_patrol(&self) -> Option<&PatrolRun> {
        self.recent.as_ref()
    }

    pub fn notifications(&self) -> &[InAppNotification] {
        &self.notifications
    }

    /// Mark one in-app notification as read and persist the notification center.
    pub fn mark_notification_read(&mut self, id: &str) -> Result<()> {
        let mut state = self.shared.lock_state();
        let Some(index) = state
            .notifications
            .iter()
            .position(|notification| notification.id == id)
        else {
            return Err(RuntimeError::new(format!("未找到通知：{id}")));
        };
        if state.notifications[index].read {
            drop(state);
            self.sync_mirrors();
            return Ok(());
        }
        let mut notifications = state.notifications.clone();
        notifications[index].read = true;
        let mut state_file = state.snapshot_file();
        state_file.notifications = notifications.clone();
        let path = state.state_path.clone();
        save_patrol_state(&path, &state_file)?;
        state.notifications = notifications;
        drop(state);
        self.sync_mirrors();
        Ok(())
    }

    /// Pause/resume system notifications; in-app notification recording keeps
    /// following `in_app_notifications`. Persisted in local desktop settings.
    pub fn set_notifications_paused(&mut self, paused: bool) -> Result<()> {
        if self.shut_down {
            return Err(RuntimeError::new("运行时已关闭，无法修改通知设置"));
        }
        if self.settings.background.patrol.notifications_paused == paused {
            return Ok(());
        }
        let mut updated = self.settings.clone();
        updated.background.patrol.notifications_paused = paused;
        validate_settings(&updated)?;
        save_settings(&self.paths.config_dir, &mut self.settings_raw, &updated)?;
        self.settings = updated;
        {
            let mut state = self.shared.lock_state();
            state.patrol = PatrolRuntimeConfig::from_background(&self.settings.background);
        }
        self.shared.wake.notify_all();
        Ok(())
    }

    /// Whether the app must stay resident in the background/tray after the
    /// last window closes.
    pub fn is_background_required(&self) -> bool {
        self.settings.http.enabled
            || self.settings.background.patrol.enabled
            || self.settings.background.autostart
            || self.settings.background.tray_resident
    }

    /// Stop the watcher, scheduler and HTTP server (idempotent). Blocks until
    /// background threads exit and the HTTP port is released.
    pub fn shutdown(&mut self) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;

        // Stop filesystem events first, then the scheduler, then HTTP.
        if let Some(mut watcher) = self.watcher.take() {
            watcher.stop();
        }
        self.scheduler_stop.store(true, Ordering::SeqCst);
        self.shared.wake.notify_all();
        if let Some(join) = self.scheduler.take()
            && join.thread().id() != std::thread::current().id()
        {
            let _ = join.join();
        }
        let had_http = self.http.status().running || self.http.status().error.is_some();
        self.http.stop();
        if had_http {
            self.shared
                .push_event(RuntimeEvent::HttpStatusChanged(self.http.status().clone()));
        }
        self.sync_mirrors();
    }

    fn sync_mirrors(&mut self) {
        let state = self.shared.lock_state();
        self.recent = state.recent_run.clone();
        self.notifications = state.notifications.clone();
    }
}

impl Drop for DesktopRuntime {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearer_tokens_are_long_random_and_unique() {
        let first = generate_bearer_token();
        let second = generate_bearer_token();
        assert!(first.starts_with("note_"));
        assert!(first.len() >= 80, "token too short: {first}");
        assert_ne!(first, second);
        let tail = &first[5..];
        assert!(tail.chars().all(|ch| ch.is_ascii_alphanumeric()));
        assert_eq!(tail.len(), 104);
        // The error formatter of DesktopSettings must not be relied on to hide
        // tokens; runtime errors never include them (covered in settings tests).
    }

    #[test]
    fn validation_helper_matches_module_function() {
        let settings = DesktopSettings::default();
        assert!(DesktopRuntime::validate_settings(&settings).is_ok());
        let mut bad = settings.clone();
        bad.background.patrol.schedule = PatrolSchedule::Interval { minutes: 0 };
        assert!(DesktopRuntime::validate_settings(&bad).is_err());
    }

    #[test]
    fn shutdown_is_idempotent_without_started_services() {
        // A runtime built on a tiny vault; drop/ shutdown must not hang.
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("vault");
        let cache = dir.path().join("cache");
        note_core::NoteService::init(&vault, None, Some(cache.clone())).unwrap();
        let note = note_core::NoteService::open(
            &vault,
            Some(cache),
            Arc::new(note_core::clock::SystemClock),
        )
        .unwrap();
        let paths = RuntimePaths::custom(dir.path().join("config"));

        struct NoopNotifier;
        impl SystemNotifier for NoopNotifier {
            fn notify(&self, _title: &str, _body: &str) -> std::result::Result<(), String> {
                Ok(())
            }
        }
        struct NoopAutostart;
        impl AutostartBackend for NoopAutostart {
            fn set_enabled(&self, _enabled: bool) -> std::result::Result<(), String> {
                Ok(())
            }
            fn is_enabled(&self) -> std::result::Result<bool, String> {
                Ok(false)
            }
        }

        let mut runtime = DesktopRuntime::with_backends(
            note,
            paths,
            Arc::new(NoopNotifier),
            Arc::new(NoopAutostart),
        )
        .unwrap();
        assert!(!runtime.is_background_required());
        assert!(runtime.recent_patrol().is_none());
        assert!(runtime.notifications().is_empty());
        runtime.shutdown();
        runtime.shutdown();
        assert!(runtime.update_settings(DesktopSettings::default()).is_err());
        assert!(runtime.run_patrol_now().is_err());
        assert!(runtime.request_patrol_now().is_err());
        assert_eq!(runtime.http_status(), HttpRuntimeStatus::stopped());
        drop(runtime);
    }
}
