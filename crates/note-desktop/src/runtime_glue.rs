//! Glue between the desktop UI and `note-runtime`: settings form models,
//! display strings, navigation mapping and HTML export helpers.
//!
//! Everything here is pure with respect to the UI (no egui) and directly
//! testable with a temporary vault/config dir.

use std::path::{Path, PathBuf};

use note_core::config::McpWriteMode;
use note_core::service::NoteService;
use note_runtime::DesktopRuntime;
use note_runtime::http_host::HttpRuntimeStatus;
use note_runtime::patrol::PatrolRun;
use note_runtime::settings::{
    BackgroundSettings, DesktopSettings, HttpSettings, NavigationTarget, PatrolSchedule,
    PatrolScope, PatrolSettings,
};

use crate::browse::{ReviewCategory, ReviewFilter, ReviewNavTarget, review_filter_for_target};

pub fn to_local_nav_target(target: NavigationTarget) -> ReviewNavTarget {
    match target {
        NavigationTarget::ReviewDue => ReviewNavTarget::ReviewDue,
        NavigationTarget::Expired => ReviewNavTarget::Expired,
        NavigationTarget::BrokenLink => ReviewNavTarget::BrokenLink,
        NavigationTarget::IndexIssue => ReviewNavTarget::IndexIssue,
        NavigationTarget::Other => ReviewNavTarget::Other,
    }
}

/// Review filter opened when a notification with `target` is clicked.
pub fn review_filter_for_nav(target: NavigationTarget) -> ReviewFilter {
    review_filter_for_target(to_local_nav_target(target))
}

pub fn nav_target_label(target: NavigationTarget) -> &'static str {
    match target {
        NavigationTarget::ReviewDue => "待复核",
        NavigationTarget::Expired => "已过期",
        NavigationTarget::BrokenLink => "断链/链接结构",
        NavigationTarget::IndexIssue => "索引异常",
        NavigationTarget::Other => "其他待处理",
    }
}

// ---------------------------------------------------------------------------
// MCP HTTP / stdio display helpers
// ---------------------------------------------------------------------------

/// One-line HTTP runtime status for the settings page, status bar and tray.
pub fn http_status_text(status: &HttpRuntimeStatus) -> String {
    if status.running {
        let scheme = status.scheme.as_deref().unwrap_or("http");
        let addr = status.bound_addr.as_deref().unwrap_or("?");
        match &status.error {
            Some(err) if !err.trim().is_empty() => {
                format!("运行中：{scheme}://{addr}/mcp（警告：{err}）")
            }
            _ => format!("运行中：{scheme}://{addr}/mcp"),
        }
    } else if let Some(err) = &status.error {
        if err.trim().is_empty() {
            "已停止".to_string()
        } else {
            format!("未运行（错误：{err}）")
        }
    } else {
        "已停止".to_string()
    }
}

pub const STDIO_MODES: [McpWriteMode; 3] = [
    McpWriteMode::ReadOnly,
    McpWriteMode::CreateOnly,
    McpWriteMode::ReadWrite,
];

pub fn stdio_mode_value(mode: McpWriteMode) -> &'static str {
    match mode {
        McpWriteMode::ReadOnly => "read-only",
        McpWriteMode::CreateOnly => "create-only",
        McpWriteMode::ReadWrite => "read-write",
    }
}

pub fn stdio_mode_label(mode: McpWriteMode) -> &'static str {
    match mode {
        McpWriteMode::ReadOnly => "read-only（只读）",
        McpWriteMode::CreateOnly => "create-only（仅创建）",
        McpWriteMode::ReadWrite => "read-write（读写）",
    }
}

/// Client configuration snippet for the local stdio MCP server. The vault path
/// is the current vault's absolute path.
pub fn stdio_client_snippet(vault_root: &Path) -> String {
    let value = serde_json::json!({
        "mcpServers": {
            "note": {
                "command": "note",
                "args": ["mcp", "--vault", vault_root.to_string_lossy()]
            }
        }
    });
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string())
}

// ---------------------------------------------------------------------------
// Settings form models
// ---------------------------------------------------------------------------

#[derive(Clone, PartialEq, Eq)]
pub struct HttpForm {
    pub enabled: bool,
    pub bind_addr: String,
    pub port: String,
    pub write_enabled: bool,
    pub bearer_token: String,
    /// UI-only: whether the token is shown in clear text.
    pub show_token: bool,
    pub tls_cert_path: String,
    pub tls_key_path: String,
    pub allow_remote_without_tls: bool,
}

/// Hand-written `Debug`: the bearer token is a secret and must never end up in
/// logs, panic output or diagnostics. Only whether a token is present is shown.
impl std::fmt::Debug for HttpForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let token_state = if self.bearer_token.is_empty() {
            "<empty>"
        } else {
            "<redacted>"
        };
        f.debug_struct("HttpForm")
            .field("enabled", &self.enabled)
            .field("bind_addr", &self.bind_addr)
            .field("port", &self.port)
            .field("write_enabled", &self.write_enabled)
            .field("bearer_token", &token_state)
            .field("show_token", &self.show_token)
            .field("tls_cert_path", &self.tls_cert_path)
            .field("tls_key_path", &self.tls_key_path)
            .field("allow_remote_without_tls", &self.allow_remote_without_tls)
            .finish()
    }
}

impl HttpForm {
    pub fn from_settings(settings: &HttpSettings) -> Self {
        Self {
            enabled: settings.enabled,
            bind_addr: settings.bind_addr.clone(),
            port: settings.port.to_string(),
            write_enabled: settings.write_enabled,
            bearer_token: settings.bearer_token.clone().unwrap_or_default(),
            show_token: false,
            tls_cert_path: settings.tls_cert_path.clone().unwrap_or_default(),
            tls_key_path: settings.tls_key_path.clone().unwrap_or_default(),
            allow_remote_without_tls: settings.allow_remote_without_tls,
        }
    }

    pub fn to_settings(&self) -> Result<HttpSettings, String> {
        let port_text = self.port.trim();
        if port_text.is_empty() {
            return Err("HTTP 端口不能为空（默认 8790）".to_string());
        }
        let port: u16 = port_text
            .parse()
            .map_err(|_| format!("HTTP 端口无效：`{port_text}`（应为 1–65535 的整数）"))?;
        if port == 0 {
            return Err("HTTP 端口必须为 1–65535（0 仅用于测试，不能保存）".to_string());
        }
        let bind_addr = self.bind_addr.trim();
        if bind_addr.is_empty() {
            return Err("HTTP 监听地址不能为空（默认 127.0.0.1）".to_string());
        }
        let token = self.bearer_token.trim();
        let cert = self.tls_cert_path.trim();
        let key = self.tls_key_path.trim();
        Ok(HttpSettings {
            enabled: self.enabled,
            bind_addr: bind_addr.to_string(),
            port,
            write_enabled: self.write_enabled,
            bearer_token: if token.is_empty() {
                None
            } else {
                Some(token.to_string())
            },
            tls_cert_path: if cert.is_empty() {
                None
            } else {
                Some(cert.to_string())
            },
            tls_key_path: if key.is_empty() {
                None
            } else {
                Some(key.to_string())
            },
            allow_remote_without_tls: self.allow_remote_without_tls,
        })
    }

    /// Generate a fresh token and fill the token field.
    pub fn generate_token(&mut self) {
        self.bearer_token = note_runtime::generate_bearer_token();
    }

    /// Rotate: replace the current token with a freshly generated one.
    pub fn rotate_token(&mut self) -> String {
        let token = note_runtime::generate_bearer_token();
        self.bearer_token = token.clone();
        token
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScheduleMode {
    #[default]
    Daily,
    Interval,
}

impl ScheduleMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Daily => "每天固定时间（本机时区）",
            Self::Interval => "固定间隔（分钟）",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundForm {
    pub tray_resident: bool,
    pub autostart: bool,
    pub patrol_enabled: bool,
    pub schedule_mode: ScheduleMode,
    pub daily_hour: u32,
    pub daily_minute: u32,
    pub interval_minutes: u32,
    pub scope_review_expired: bool,
    pub scope_link_structure: bool,
    pub scope_index_health: bool,
    pub system_notifications: bool,
    pub in_app_notifications: bool,
    pub include_titles_in_notifications: bool,
    pub notifications_paused: bool,
}

impl BackgroundForm {
    pub fn from_settings(settings: &BackgroundSettings) -> Self {
        let (schedule_mode, daily_hour, daily_minute, interval_minutes) = match settings
            .patrol
            .schedule
        {
            PatrolSchedule::Daily { hour, minute } => {
                (ScheduleMode::Daily, hour as u32, minute as u32, 30)
            }
            PatrolSchedule::Interval { minutes } => (ScheduleMode::Interval, 9, 0, minutes.max(1)),
        };
        Self {
            tray_resident: settings.tray_resident,
            autostart: settings.autostart,
            patrol_enabled: settings.patrol.enabled,
            schedule_mode,
            daily_hour,
            daily_minute,
            interval_minutes,
            scope_review_expired: settings.patrol.scope.review_expired,
            scope_link_structure: settings.patrol.scope.link_structure,
            scope_index_health: settings.patrol.scope.index_health,
            system_notifications: settings.system_notifications,
            in_app_notifications: settings.in_app_notifications,
            include_titles_in_notifications: settings.include_titles_in_notifications,
            notifications_paused: settings.patrol.notifications_paused,
        }
    }

    pub fn to_settings(&self) -> Result<BackgroundSettings, String> {
        let schedule = match self.schedule_mode {
            ScheduleMode::Daily => {
                if self.daily_hour > 23 {
                    return Err("每日巡检时间的小时须为 0–23".to_string());
                }
                if self.daily_minute > 59 {
                    return Err("每日巡检时间的分钟须为 0–59".to_string());
                }
                PatrolSchedule::Daily {
                    hour: self.daily_hour as u8,
                    minute: self.daily_minute as u8,
                }
            }
            ScheduleMode::Interval => {
                if self.interval_minutes == 0 {
                    return Err("间隔巡检的分钟数须 ≥ 1".to_string());
                }
                PatrolSchedule::Interval {
                    minutes: self.interval_minutes,
                }
            }
        };
        Ok(BackgroundSettings {
            tray_resident: self.tray_resident,
            autostart: self.autostart,
            patrol: PatrolSettings {
                enabled: self.patrol_enabled,
                schedule,
                scope: PatrolScope {
                    review_expired: self.scope_review_expired,
                    link_structure: self.scope_link_structure,
                    index_health: self.scope_index_health,
                },
                notifications_paused: self.notifications_paused,
            },
            system_notifications: self.system_notifications,
            in_app_notifications: self.in_app_notifications,
            include_titles_in_notifications: self.include_titles_in_notifications,
        })
    }
}

/// Replace only the HTTP section of `base` with the form values.
pub fn apply_http_form(base: &DesktopSettings, form: &HttpForm) -> Result<DesktopSettings, String> {
    let mut next = base.clone();
    next.http = form.to_settings()?;
    Ok(next)
}

/// Replace only the background section of `base` with the form values.
pub fn apply_background_form(
    base: &DesktopSettings,
    form: &BackgroundForm,
) -> Result<DesktopSettings, String> {
    let mut next = base.clone();
    next.background = form.to_settings()?;
    Ok(next)
}

pub fn schedule_label(schedule: &PatrolSchedule) -> String {
    match schedule {
        PatrolSchedule::Daily { hour, minute } => format!("每天 {hour:02}:{minute:02}"),
        PatrolSchedule::Interval { minutes } => format!("每 {minutes} 分钟"),
    }
}

pub fn patrol_enabled_text(settings: &BackgroundSettings) -> String {
    if settings.patrol.enabled {
        format!("已启用（{}）", schedule_label(&settings.patrol.schedule))
    } else {
        "未启用".to_string()
    }
}

/// Short patrol status line for the tray menu / settings header.
pub fn patrol_status_text(settings: &BackgroundSettings, recent: Option<&PatrolRun>) -> String {
    let paused = if settings.patrol.notifications_paused {
        " · 通知已暂停"
    } else {
        ""
    };
    match (settings.patrol.enabled, recent) {
        (false, _) => format!("未启用{paused}"),
        (true, None) => format!(
            "已启用（{}）· 尚未运行{paused}",
            schedule_label(&settings.patrol.schedule)
        ),
        (true, Some(run)) => format!(
            "已启用（{}）· 最近：{}，{} 项（新增 {}）{paused}",
            schedule_label(&settings.patrol.schedule),
            run.finished_at.format("%m-%d %H:%M"),
            run.total_findings,
            run.new_findings
        ),
    }
}

/// Multi-line summary of the most recent patrol run.
pub fn patrol_run_summary(run: &PatrolRun) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!("巡检摘要：{}", run.summary));
    lines.push(format!(
        "开始：{} · 结束：{}",
        run.started_at.format("%Y-%m-%d %H:%M:%S UTC"),
        run.finished_at.format("%Y-%m-%d %H:%M:%S UTC")
    ));
    lines.push(format!(
        "发现问题：共 {} 项，其中新出现/重新出现 {} 项（已按去重键避免重复通知）",
        run.total_findings, run.new_findings
    ));
    if run.notified_system {
        lines.push(format!(
            "系统通知：{}",
            match &run.system_notification_error {
                Some(err) => format!("部分失败：{err}"),
                None => "已发送摘要".to_string(),
            }
        ));
    } else if let Some(err) = &run.system_notification_error {
        lines.push(format!("系统通知失败：{err}"));
    } else {
        lines.push("系统通知：未发送（可能已暂停或关闭）".to_string());
    }
    for finding in run.findings.iter().take(12) {
        lines.push(format!(
            "· [{}] {} — {}",
            nav_target_label(finding.target),
            finding.title,
            finding.detail
        ));
    }
    if run.findings.len() > 12 {
        lines.push(format!(
            "… 其余 {} 项见应用内通知或评审视图",
            run.findings.len() - 12
        ));
    }
    lines
}

// ---------------------------------------------------------------------------
// HTML export
// ---------------------------------------------------------------------------

/// Export a note to `<vault>/exports/<sanitized-title>.html` and return the
/// exact path written. Never accepts a caller-supplied path: the file name is
/// derived from the sanitized title and always lives in `<vault>/exports/`.
pub fn export_note_html_to_vault(
    note: &NoteService,
    id: &str,
    title: &str,
) -> Result<PathBuf, String> {
    let dest = crate::security::export_dest_path(&note.vault_root, title);
    note_runtime::export_note_html(note, id, &dest)
        .map_err(|err| format!("导出 HTML 失败：{err}"))?;
    Ok(dest)
}

/// True when an export path stays inside `<vault>/exports/` (defense in depth
/// for the path displayed to the user).
pub fn export_path_is_safe(vault_root: &Path, dest: &Path) -> bool {
    let exports = vault_root.join("exports");
    dest.parent() == Some(exports.as_path())
        && dest.extension().and_then(|e| e.to_str()) == Some("html")
}

/// Convenience wrapper for the settings page: validate + persist a new setting
/// and return the effective settings or the error message (runtime keeps the
/// previous settings on failure).
pub fn try_update_settings(
    runtime: &mut DesktopRuntime,
    candidate: DesktopSettings,
) -> Result<DesktopSettings, String> {
    runtime
        .update_settings(candidate)
        .map_err(|err| format!("更新设置失败（已保留原设置与服务状态）：{err}"))
}

/// All review categories shown by the review view chips (with labels).
pub fn review_category_chips() -> Vec<(ReviewCategory, &'static str)> {
    ReviewCategory::ALL
        .iter()
        .map(|c| (*c, c.label()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use note_core::model::{Actor, CreateInput, TrustInput, UpdateInput, WriteContext};
    use note_runtime::RuntimePaths;
    use note_runtime::settings::UiSettings;
    use std::sync::Arc;

    use note_runtime::autostart::AutostartBackend;
    use note_runtime::notifier::SystemNotifier;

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

    fn test_runtime(dir: &tempfile::TempDir, note: NoteService) -> DesktopRuntime {
        DesktopRuntime::with_backends(
            note,
            RuntimePaths::custom(dir.path().join("config")),
            Arc::new(NoopNotifier),
            Arc::new(NoopAutostart),
        )
        .unwrap()
    }

    #[test]
    fn http_status_text_covers_stopped_running_and_error() {
        let stopped = HttpRuntimeStatus {
            running: false,
            scheme: None,
            bound_addr: None,
            error: None,
        };
        assert_eq!(http_status_text(&stopped), "已停止");
        let running = HttpRuntimeStatus {
            running: true,
            scheme: Some("http".into()),
            bound_addr: Some("127.0.0.1:8790".into()),
            error: None,
        };
        assert_eq!(
            http_status_text(&running),
            "运行中：http://127.0.0.1:8790/mcp"
        );
        let failed = HttpRuntimeStatus {
            running: false,
            scheme: None,
            bound_addr: None,
            error: Some("端口已被占用".into()),
        };
        assert_eq!(http_status_text(&failed), "未运行（错误：端口已被占用）");
        let running_warn = HttpRuntimeStatus {
            running: true,
            scheme: Some("https".into()),
            bound_addr: Some("0.0.0.0:9443".into()),
            error: Some("证书警告".into()),
        };
        assert!(http_status_text(&running_warn).contains("https://0.0.0.0:9443/mcp"));
        assert!(http_status_text(&running_warn).contains("证书警告"));
    }

    #[test]
    fn stdio_snippet_uses_command_note_and_absolute_vault() {
        let snippet = stdio_client_snippet(Path::new("E:\\notes\\my-notes"));
        let parsed: serde_json::Value = serde_json::from_str(&snippet).unwrap();
        let server = &parsed["mcpServers"]["note"];
        assert_eq!(server["command"], "note");
        let args = server["args"].as_array().unwrap();
        assert_eq!(args[0], "mcp");
        assert_eq!(args[1], "--vault");
        assert_eq!(args[2], "E:\\notes\\my-notes");
        // Relative paths remain representable; caller passes the canonical vault.
        assert_eq!(stdio_mode_value(McpWriteMode::CreateOnly), "create-only");
        assert!(stdio_mode_label(McpWriteMode::ReadOnly).contains("只读"));
    }

    #[test]
    fn http_form_roundtrips_and_rejects_bad_ports() {
        let settings = HttpSettings::default();
        let mut form = HttpForm::from_settings(&settings);
        assert_eq!(form.port, "8790");
        assert!(!form.enabled);
        assert_eq!(form.to_settings().unwrap(), settings);

        form.enabled = true;
        form.write_enabled = true;
        form.bearer_token = "  note_token  ".into();
        form.tls_cert_path = " cert.pem ".into();
        form.tls_key_path = String::new();
        let parsed = form.to_settings().unwrap();
        assert!(parsed.enabled && parsed.write_enabled);
        assert_eq!(parsed.bearer_token.as_deref(), Some("note_token"));
        assert_eq!(parsed.tls_cert_path.as_deref(), Some("cert.pem"));
        assert_eq!(parsed.tls_key_path, None);

        for bad in ["", "abc", "70000", "-1", "0"] {
            form.port = bad.into();
            let err = form.to_settings().unwrap_err();
            assert!(err.contains("端口"), "port {bad:?} error: {err}");
        }
        form.port = "8790".into();
        form.bind_addr = "  ".into();
        assert!(form.to_settings().is_err());

        form.bind_addr = "127.0.0.1".into();
        let generated = form.rotate_token();
        assert!(generated.starts_with("note_"));
        assert_eq!(form.bearer_token, generated);
        assert_ne!(generated, "note_token");
    }

    #[test]
    fn background_form_roundtrips_schedules_and_rejects_invalid_values() {
        let mut settings = BackgroundSettings::default();
        settings.patrol.schedule = PatrolSchedule::Daily { hour: 7, minute: 5 };
        let form = BackgroundForm::from_settings(&settings);
        assert_eq!(form.daily_hour, 7);
        assert_eq!(form.daily_minute, 5);
        assert_eq!(form.schedule_mode, ScheduleMode::Daily);
        assert_eq!(form.to_settings().unwrap(), settings);

        let mut interval = form.clone();
        interval.schedule_mode = ScheduleMode::Interval;
        interval.interval_minutes = 45;
        interval.patrol_enabled = true;
        let converted = interval.to_settings().unwrap();
        assert_eq!(
            converted.patrol.schedule,
            PatrolSchedule::Interval { minutes: 45 }
        );
        assert_eq!(schedule_label(&converted.patrol.schedule), "每 45 分钟");
        interval.interval_minutes = 0;
        assert!(interval.to_settings().unwrap_err().contains("分钟"));

        let mut bad_hour = form.clone();
        bad_hour.daily_hour = 24;
        assert!(bad_hour.to_settings().unwrap_err().contains("小时"));
        bad_hour.daily_hour = 23;
        bad_hour.daily_minute = 60;
        assert!(bad_hour.to_settings().unwrap_err().contains("分钟"));
    }

    #[test]
    fn settings_update_applies_and_rolls_back_on_failure() {
        let (dir, note) = temp_vault();
        let mut runtime = test_runtime(&dir, note.clone());
        let base = runtime.settings().clone();
        assert!(!base.http.enabled, "HTTP is off by default");
        assert!(!base.background.patrol.enabled, "patrol is off by default");
        assert!(!base.background.autostart);
        assert!(!base.background.tray_resident);

        // Enable HTTP with no token -> runtime rejects and keeps the old settings.
        let mut http_form = HttpForm::from_settings(&base.http);
        http_form.enabled = true;
        http_form.bearer_token.clear();
        let candidate = apply_http_form(&base, &http_form).unwrap();
        let err = try_update_settings(&mut runtime, candidate).unwrap_err();
        assert!(
            err.contains("token") || err.contains("令牌") || err.contains("bearer"),
            "{err}"
        );
        assert_eq!(
            runtime.settings(),
            &base,
            "failed update must keep old settings"
        );
        assert!(!runtime.http_status().running);

        // Enable with a token on an ephemeral port: starts and reports running.
        http_form.port = "0".into();
        assert!(
            apply_http_form(&base, &http_form).is_err(),
            "port 0 not allowed by form"
        );

        // Persist a valid background change only, without touching HTTP.
        let mut bg = BackgroundForm::from_settings(&base.background);
        bg.tray_resident = true;
        bg.patrol_enabled = true;
        bg.in_app_notifications = true;
        let updated = apply_background_form(&base, &bg).unwrap();
        let saved = try_update_settings(&mut runtime, updated.clone()).unwrap();
        assert_eq!(saved, updated);
        assert_eq!(runtime.settings(), &updated);
        assert!(
            runtime.is_background_required(),
            "patrol/tray means background is required"
        );

        // Invalid http candidate is rejected and previous settings survive.
        let mut bad_http = HttpForm::from_settings(&base.http);
        bad_http.enabled = true;
        bad_http.bearer_token = "note_test_token".into();
        bad_http.bind_addr = "0.0.0.0".into(); // non-loopback without TLS/proxy opt-in
        let candidate = apply_http_form(runtime.settings(), &bad_http).unwrap();
        let err = try_update_settings(&mut runtime, candidate).unwrap_err();
        assert!(!err.is_empty());
        assert_eq!(
            runtime.settings(),
            &updated,
            "old settings preserved after failure"
        );
        runtime.shutdown();
    }

    #[test]
    fn ui_settings_roundtrip_and_export_writes_safe_html_into_exports() {
        let (dir, note) = temp_vault();
        let id = {
            let created = note
                .create(
                    CreateInput {
                        title: "Export <Demo> / safe".into(),
                        body: "Hello <script>alert('xss')</script> **bold**\n\n- [ ] task\n".into(),
                        verified: true,
                        verification_basis: Some("manual test".into()),
                        ..CreateInput::default()
                    },
                    Actor::Human,
                )
                .unwrap();
            let id = created.note.id.clone();
            let rev = created.note.revision.clone();
            note.trust(
                &id,
                &rev,
                TrustInput {
                    trusted: true,
                    basis: Some("looks good".into()),
                },
                &WriteContext::human(),
            )
            .unwrap();
            // A later metadata edit keeps trust; body stays as-is.
            let _ = note.update(
                &id,
                &note.read_by_id(&id).unwrap().revision,
                UpdateInput {
                    tags: Some(vec!["export".into()]),
                    ..UpdateInput::default()
                },
                &WriteContext::human(),
            );
            id
        };
        let title = note.read_by_id(&id).unwrap().metadata.unwrap().title;
        let path = export_note_html_to_vault(&note, &id, &title).unwrap();
        assert!(
            export_path_is_safe(&note.vault_root, &path),
            "{}",
            path.display()
        );
        assert_eq!(path.parent().unwrap(), note.vault_root.join("exports"));
        assert!(path.exists());
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("html"));
        let html = std::fs::read_to_string(&path).unwrap();
        assert!(
            !html.contains("<script>alert('xss')</script>"),
            "raw script must be escaped"
        );
        assert!(
            html.contains("&lt;script&gt;"),
            "escaped script text present"
        );
        assert!(
            !html.to_ascii_lowercase().contains("<script"),
            "export must not contain script tags"
        );
        assert!(
            html.contains("人工已核实") || html.contains("human"),
            "verifier shown: {html}"
        );
        assert!(
            html.contains("可信") || html.contains("trusted"),
            "trust shown"
        );
        // Export path sanitization strips traversal attempts from the title.
        let evil_path = export_note_html_to_vault(&note, &id, "../../escape").unwrap();
        assert_eq!(evil_path.parent().unwrap(), note.vault_root.join("exports"));
        assert!(export_path_is_safe(&note.vault_root, &evil_path));

        // UI settings can be updated via the runtime and persisted.
        let mut runtime = test_runtime(&dir, note.clone());
        let mut next = runtime.settings().clone();
        next.ui = UiSettings {
            graph_layout: "grid".into(),
            graph_show_isolated: false,
            graph_show_broken: false,
            graph_tag_filter: "rust".into(),
            editor_mode_default: "source".into(),
        };
        let saved = runtime.update_settings(next.clone()).unwrap();
        assert_eq!(saved.ui, next.ui);
        assert_eq!(runtime.settings().ui.graph_layout, "grid");
        runtime.shutdown();
    }

    #[test]
    fn http_form_debug_redacts_bearer_token() {
        let secret = "note_test_SUPER_SECRET_TOKEN_1234567890";
        let mut form = HttpForm::from_settings(&HttpSettings::default());
        assert!(format!("{form:?}").contains("<empty>"));
        form.enabled = true;
        form.bearer_token = secret.to_string();
        form.show_token = true;
        let debug = format!("{form:?}");
        assert!(!debug.contains(secret), "secret leaked in Debug: {debug}");
        assert!(!debug.contains("SUPER_SECRET"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");
        assert!(debug.contains("HttpForm"), "{debug}");
        assert!(debug.contains("port") || debug.contains("bearer_token"));
    }
}
