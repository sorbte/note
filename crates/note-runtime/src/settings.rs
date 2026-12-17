//! Local desktop settings and atomic local file helpers.
//!
//! Desktop settings (including HTTP bearer tokens and TLS paths) live in the
//! per-user config directory returned by [`RuntimePaths`], never in the vault
//! (`.note/config.toml` holds vault-level stdio configuration only).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Result, RuntimeError};

pub const SETTINGS_FILE_NAME: &str = "desktop-settings.toml";
pub const PATROL_STATE_FILE_NAME: &str = "patrol-state.json";
pub const DEFAULT_BIND_ADDR: &str = "127.0.0.1";
pub const DEFAULT_HTTP_PORT: u16 = 8790;

/// Per-user desktop runtime configuration directory.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimePaths {
    pub config_dir: PathBuf,
}

impl RuntimePaths {
    /// Platform-appropriate per-user config directory (e.g. `%APPDATA%` on
    /// Windows, `~/.config/note` on Linux, Application Support on macOS).
    pub fn platform_default() -> Self {
        let config_dir = directories::ProjectDirs::from("", "note", "note")
            .map(|dirs| dirs.config_dir().to_path_buf())
            .or_else(|| directories::BaseDirs::new().map(|dirs| dirs.config_dir().join("note")))
            .unwrap_or_else(|| std::env::temp_dir().join("note-desktop-config"));
        Self { config_dir }
    }

    /// Explicit config directory (used by tests and `--config-dir`).
    pub fn custom(config_dir: PathBuf) -> Self {
        Self { config_dir }
    }

    pub fn settings_path(&self) -> PathBuf {
        self.config_dir.join(SETTINGS_FILE_NAME)
    }

    pub fn patrol_state_path(&self) -> PathBuf {
        self.config_dir.join(PATROL_STATE_FILE_NAME)
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct DesktopSettings {
    pub http: HttpSettings,
    pub background: BackgroundSettings,
    pub ui: UiSettings,
}

/// Hand-written so nested settings (notably `HttpSettings::bearer_token`) are
/// printed through their redacted `Debug` implementations.
impl std::fmt::Debug for DesktopSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DesktopSettings")
            .field("http", &self.http)
            .field("background", &self.background)
            .field("ui", &self.ui)
            .finish()
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct HttpSettings {
    pub enabled: bool,
    pub bind_addr: String,
    pub port: u16,
    pub write_enabled: bool,
    pub bearer_token: Option<String>,
    pub tls_cert_path: Option<String>,
    pub tls_key_path: Option<String>,
    pub allow_remote_without_tls: bool,
}

/// Never print the raw bearer token in debug output/logs; show only whether a
/// token is configured. Field access, serde and `PartialEq` are unchanged.
impl std::fmt::Debug for HttpSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpSettings")
            .field("enabled", &self.enabled)
            .field("bind_addr", &self.bind_addr)
            .field("port", &self.port)
            .field("write_enabled", &self.write_enabled)
            .field(
                "bearer_token",
                &self.bearer_token.as_ref().map(|_| "<redacted>"),
            )
            .field("tls_cert_path", &self.tls_cert_path)
            .field("tls_key_path", &self.tls_key_path)
            .field("allow_remote_without_tls", &self.allow_remote_without_tls)
            .finish()
    }
}

impl Default for HttpSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            bind_addr: DEFAULT_BIND_ADDR.to_string(),
            port: DEFAULT_HTTP_PORT,
            write_enabled: false,
            bearer_token: None,
            tls_cert_path: None,
            tls_key_path: None,
            allow_remote_without_tls: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BackgroundSettings {
    pub tray_resident: bool,
    pub autostart: bool,
    pub patrol: PatrolSettings,
    pub system_notifications: bool,
    pub in_app_notifications: bool,
    pub include_titles_in_notifications: bool,
}

impl Default for BackgroundSettings {
    fn default() -> Self {
        Self {
            tray_resident: false,
            autostart: false,
            patrol: PatrolSettings::default(),
            system_notifications: false,
            in_app_notifications: true,
            include_titles_in_notifications: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct PatrolSettings {
    pub enabled: bool,
    pub schedule: PatrolSchedule,
    pub scope: PatrolScope,
    pub notifications_paused: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PatrolSchedule {
    /// Local wall-clock time every day.
    Daily { hour: u8, minute: u8 },
    /// Elapsed-time interval between runs; a missed interval catches up once.
    Interval { minutes: u32 },
}

impl Default for PatrolSchedule {
    fn default() -> Self {
        Self::Daily { hour: 9, minute: 0 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PatrolScope {
    pub review_expired: bool,
    pub link_structure: bool,
    pub index_health: bool,
}

impl Default for PatrolScope {
    fn default() -> Self {
        Self {
            review_expired: true,
            link_structure: true,
            index_health: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiSettings {
    pub graph_layout: String,
    pub graph_show_isolated: bool,
    pub graph_show_broken: bool,
    pub graph_tag_filter: String,
    pub editor_mode_default: String,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            graph_layout: "circle".to_string(),
            graph_show_isolated: true,
            graph_show_broken: true,
            graph_tag_filter: String::new(),
            editor_mode_default: "wysiwyg".to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum NavigationTarget {
    ReviewDue,
    Expired,
    BrokenLink,
    IndexIssue,
    Other,
}

/// True only for loopback bind addresses (`localhost`, `127.0.0.0/8`, `::1`
/// and IPv4-mapped loopback addresses).
pub fn is_loopback_bind_addr(addr: &str) -> bool {
    let addr = addr.trim();
    if addr.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let unbracketed = addr
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(addr);
    match unbracketed.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => v4.is_loopback(),
        Ok(IpAddr::V6(v6)) => {
            v6.is_loopback()
                || v6
                    .to_ipv4_mapped()
                    .is_some_and(|mapped| mapped.is_loopback())
        }
        Err(_) => false,
    }
}

fn non_empty_trimmed(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// Validate HTTP settings. Error messages never contain the bearer token or
/// any other credential value.
pub fn validate_http_settings(http: &HttpSettings) -> Result<()> {
    if http.bind_addr.trim().is_empty() {
        return Err(RuntimeError::new("HTTP 监听地址（bind_addr）不能为空"));
    }
    if http.port == 0 {
        return Err(RuntimeError::new("HTTP 端口（port）必须大于 0"));
    }
    let cert = non_empty_trimmed(&http.tls_cert_path);
    let key = non_empty_trimmed(&http.tls_key_path);
    match (
        http.tls_cert_path.is_some(),
        cert,
        http.tls_key_path.is_some(),
        key,
    ) {
        (true, None, _, _) => {
            return Err(RuntimeError::new("TLS 证书路径（tls_cert_path）不能为空"));
        }
        (_, _, true, None) => {
            return Err(RuntimeError::new("TLS 私钥路径（tls_key_path）不能为空"));
        }
        _ => {}
    }
    let tls_pair = match (cert, key) {
        (Some(_), Some(_)) => true,
        (None, None) => false,
        (Some(_), None) | (None, Some(_)) => {
            return Err(RuntimeError::new(
                "TLS 证书与私钥必须同时配置（tls_cert_path 与 tls_key_path 要么都提供，要么都不提供）",
            ));
        }
    };
    if http.enabled && non_empty_trimmed(&http.bearer_token).is_none() {
        return Err(RuntimeError::new(
            "启用 HTTP 服务前必须设置非空的访问令牌（bearer_token）",
        ));
    }
    if !is_loopback_bind_addr(&http.bind_addr) && !tls_pair && !http.allow_remote_without_tls {
        return Err(RuntimeError::new(
            "HTTP 监听非回环地址时必须同时配置 TLS 证书与私钥，或显式允许位于可信 TLS 反向代理之后（allow_remote_without_tls = true）",
        ));
    }
    Ok(())
}

pub fn validate_schedule(schedule: &PatrolSchedule) -> Result<()> {
    match schedule {
        PatrolSchedule::Daily { hour, minute } => {
            if *hour > 23 {
                return Err(RuntimeError::new(format!(
                    "巡检每日时间不合法：hour={hour}（必须在 0-23 之间）"
                )));
            }
            if *minute > 59 {
                return Err(RuntimeError::new(format!(
                    "巡检每日时间不合法：minute={minute}（必须在 0-59 之间）"
                )));
            }
        }
        PatrolSchedule::Interval { minutes } => {
            if *minutes < 1 {
                return Err(RuntimeError::new("巡检间隔不合法：minutes 必须大于等于 1"));
            }
        }
    }
    Ok(())
}

pub fn validate_settings(settings: &DesktopSettings) -> Result<()> {
    validate_http_settings(&settings.http)?;
    validate_schedule(&settings.background.patrol.schedule)?;
    Ok(())
}

/// Write `bytes` to `path` via a uniquely named sibling temp file, fsync and
/// rename. On Unix `private` requests mode 0600. The target is never partially
/// written; failures leave the previous file in place and remove the temp file.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!(".note-runtime-tmp-{}.tmp", ulid::Ulid::generate()));
    #[cfg(not(unix))]
    let _ = private;
    let write_result = (|| -> std::io::Result<()> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            if private {
                options.mode(0o600);
            }
        }
        let mut file = options.open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::PermissionsExt;
        if let Err(err) = fs::set_permissions(&temp, fs::Permissions::from_mode(0o600)) {
            let _ = fs::remove_file(&temp);
            return Err(err);
        }
    }
    if let Err(err) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    note_core::platform::sync_dir_best_effort(parent);
    Ok(())
}

// ---------------------------------------------------------------------------
// Settings document layer: preserves unknown keys from the local settings file.
// ---------------------------------------------------------------------------

struct Schema {
    fields: &'static [(&'static str, Option<&'static Schema>)],
}

static SCOPE_SCHEMA: Schema = Schema {
    fields: &[
        ("review_expired", None),
        ("link_structure", None),
        ("index_health", None),
    ],
};

static PATROL_SCHEMA: Schema = Schema {
    fields: &[
        ("enabled", None),
        ("schedule", None),
        ("scope", Some(&SCOPE_SCHEMA)),
        ("notifications_paused", None),
    ],
};

static BACKGROUND_SCHEMA: Schema = Schema {
    fields: &[
        ("tray_resident", None),
        ("autostart", None),
        ("patrol", Some(&PATROL_SCHEMA)),
        ("system_notifications", None),
        ("in_app_notifications", None),
        ("include_titles_in_notifications", None),
    ],
};

static HTTP_SCHEMA: Schema = Schema {
    fields: &[
        ("enabled", None),
        ("bind_addr", None),
        ("port", None),
        ("write_enabled", None),
        ("bearer_token", None),
        ("tls_cert_path", None),
        ("tls_key_path", None),
        ("allow_remote_without_tls", None),
    ],
};

static UI_SCHEMA: Schema = Schema {
    fields: &[
        ("graph_layout", None),
        ("graph_show_isolated", None),
        ("graph_show_broken", None),
        ("graph_tag_filter", None),
        ("editor_mode_default", None),
    ],
};

static SETTINGS_SCHEMA: Schema = Schema {
    fields: &[
        ("http", Some(&HTTP_SCHEMA)),
        ("background", Some(&BACKGROUND_SCHEMA)),
        ("ui", Some(&UI_SCHEMA)),
    ],
};

/// Merge known keys from `new` into `raw`, deleting known keys that are absent
/// from `new` (e.g. an `Option` cleared to `None`) while leaving unknown keys
/// at every schema level untouched.
fn merge_known(raw: &mut toml::Table, new: &toml::Table, schema: &Schema) {
    for (name, child_schema) in schema.fields {
        let Some(new_value) = new.get(*name) else {
            raw.remove(*name);
            continue;
        };
        match (raw.get_mut(*name), new_value, child_schema) {
            (Some(toml::Value::Table(raw_child)), toml::Value::Table(new_child), Some(child)) => {
                merge_known(raw_child, new_child, child);
            }
            (Some(existing), new_value, _) => {
                *existing = new_value.clone();
            }
            (None, new_value, _) => {
                raw.insert((*name).to_string(), new_value.clone());
            }
        }
    }
}

fn insert_string_option(table: &mut toml::Table, key: &str, value: &Option<String>) {
    if let Some(value) = value {
        table.insert(key.to_string(), toml::Value::String(value.clone()));
    }
}

fn settings_to_table(settings: &DesktopSettings) -> toml::Table {
    let mut root = toml::Table::new();

    let mut http = toml::Table::new();
    http.insert(
        "enabled".to_string(),
        toml::Value::Boolean(settings.http.enabled),
    );
    http.insert(
        "bind_addr".to_string(),
        toml::Value::String(settings.http.bind_addr.clone()),
    );
    http.insert(
        "port".to_string(),
        toml::Value::Integer(i64::from(settings.http.port)),
    );
    http.insert(
        "write_enabled".to_string(),
        toml::Value::Boolean(settings.http.write_enabled),
    );
    insert_string_option(&mut http, "bearer_token", &settings.http.bearer_token);
    insert_string_option(&mut http, "tls_cert_path", &settings.http.tls_cert_path);
    insert_string_option(&mut http, "tls_key_path", &settings.http.tls_key_path);
    http.insert(
        "allow_remote_without_tls".to_string(),
        toml::Value::Boolean(settings.http.allow_remote_without_tls),
    );
    root.insert("http".to_string(), toml::Value::Table(http));

    let mut scope = toml::Table::new();
    scope.insert(
        "review_expired".to_string(),
        toml::Value::Boolean(settings.background.patrol.scope.review_expired),
    );
    scope.insert(
        "link_structure".to_string(),
        toml::Value::Boolean(settings.background.patrol.scope.link_structure),
    );
    scope.insert(
        "index_health".to_string(),
        toml::Value::Boolean(settings.background.patrol.scope.index_health),
    );

    let mut schedule = toml::Table::new();
    match &settings.background.patrol.schedule {
        PatrolSchedule::Daily { hour, minute } => {
            schedule.insert("kind".to_string(), toml::Value::String("daily".into()));
            schedule.insert("hour".to_string(), toml::Value::Integer(i64::from(*hour)));
            schedule.insert(
                "minute".to_string(),
                toml::Value::Integer(i64::from(*minute)),
            );
        }
        PatrolSchedule::Interval { minutes } => {
            schedule.insert("kind".to_string(), toml::Value::String("interval".into()));
            schedule.insert(
                "minutes".to_string(),
                toml::Value::Integer(i64::from(*minutes)),
            );
        }
    }

    let mut patrol = toml::Table::new();
    patrol.insert(
        "enabled".to_string(),
        toml::Value::Boolean(settings.background.patrol.enabled),
    );
    patrol.insert("schedule".to_string(), toml::Value::Table(schedule));
    patrol.insert("scope".to_string(), toml::Value::Table(scope));
    patrol.insert(
        "notifications_paused".to_string(),
        toml::Value::Boolean(settings.background.patrol.notifications_paused),
    );

    let mut background = toml::Table::new();
    background.insert(
        "tray_resident".to_string(),
        toml::Value::Boolean(settings.background.tray_resident),
    );
    background.insert(
        "autostart".to_string(),
        toml::Value::Boolean(settings.background.autostart),
    );
    background.insert("patrol".to_string(), toml::Value::Table(patrol));
    background.insert(
        "system_notifications".to_string(),
        toml::Value::Boolean(settings.background.system_notifications),
    );
    background.insert(
        "in_app_notifications".to_string(),
        toml::Value::Boolean(settings.background.in_app_notifications),
    );
    background.insert(
        "include_titles_in_notifications".to_string(),
        toml::Value::Boolean(settings.background.include_titles_in_notifications),
    );
    root.insert("background".to_string(), toml::Value::Table(background));

    let mut ui = toml::Table::new();
    ui.insert(
        "graph_layout".to_string(),
        toml::Value::String(settings.ui.graph_layout.clone()),
    );
    ui.insert(
        "graph_show_isolated".to_string(),
        toml::Value::Boolean(settings.ui.graph_show_isolated),
    );
    ui.insert(
        "graph_show_broken".to_string(),
        toml::Value::Boolean(settings.ui.graph_show_broken),
    );
    ui.insert(
        "graph_tag_filter".to_string(),
        toml::Value::String(settings.ui.graph_tag_filter.clone()),
    );
    ui.insert(
        "editor_mode_default".to_string(),
        toml::Value::String(settings.ui.editor_mode_default.clone()),
    );
    root.insert("ui".to_string(), toml::Value::Table(ui));

    root
}

/// Load local desktop settings. A missing file yields defaults. Parse errors
/// report only the TOML message (never the file excerpt, which could contain a
/// bearer token).
pub(crate) fn load_settings(config_dir: &Path) -> Result<(DesktopSettings, toml::Table)> {
    let path = config_dir.join(SETTINGS_FILE_NAME);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok((DesktopSettings::default(), toml::Table::new()));
        }
        Err(err) => {
            return Err(RuntimeError::io(
                format!("读取本机配置文件失败（{}）", path.display()),
                &err,
            ));
        }
    };
    let text = String::from_utf8(bytes).map_err(|_| {
        RuntimeError::new(format!(
            "本机配置文件不是有效的 UTF-8 文本（{}）",
            path.display()
        ))
    })?;
    let table: toml::Table = toml::from_str(&text).map_err(|err| {
        RuntimeError::new(format!(
            "解析本机配置文件失败（{}）：{}",
            path.display(),
            err.message()
        ))
    })?;
    let settings: DesktopSettings = table.clone().try_into().map_err(|err: toml::de::Error| {
        RuntimeError::new(format!(
            "解析本机配置文件失败（{}）：{}",
            path.display(),
            err.message()
        ))
    })?;
    Ok((settings, table))
}

/// Atomically persist local desktop settings, preserving unknown fields from
/// `raw` and updating `raw` only after the write succeeded.
pub(crate) fn save_settings(
    config_dir: &Path,
    raw: &mut toml::Table,
    settings: &DesktopSettings,
) -> Result<()> {
    let path = config_dir.join(SETTINGS_FILE_NAME);
    let new_table = settings_to_table(settings);
    let mut merged = raw.clone();
    merge_known(&mut merged, &new_table, &SETTINGS_SCHEMA);
    let text = toml::to_string_pretty(&merged)
        .map_err(|err| RuntimeError::new(format!("序列化本机设置失败：{err}")))?;
    atomic_write(&path, text.as_bytes(), true).map_err(|err| {
        RuntimeError::io(format!("写入本机配置文件失败（{}）", path.display()), &err)
    })?;
    *raw = merged;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    #[test]
    fn debug_output_redacts_bearer_token_everywhere() {
        let token = "debug-output-secret-bearer-token-0123456789";
        let mut settings = DesktopSettings::default();
        settings.http.enabled = true;
        settings.http.bearer_token = Some(token.to_string());

        let http_debug = format!("{:?}", settings.http);
        let desktop_debug = format!("{:?}", settings);
        // Nested containers and debug pretty-printing must not reveal it either.
        let pretty = format!("{settings:#?}");
        let nested = format!("{:?}", vec![settings.clone()]);

        for rendered in [&http_debug, &desktop_debug, &pretty, &nested] {
            assert!(
                !rendered.contains(token),
                "token leaked in Debug output: {rendered}"
            );
            assert!(
                rendered.contains("<redacted>"),
                "redaction marker missing: {rendered}"
            );
        }
        assert!(http_debug.contains("HttpSettings"), "{http_debug}");
        assert!(desktop_debug.contains("DesktopSettings"), "{desktop_debug}");

        // Redaction is display-only: the token is still stored, comparable and
        // serialized as before (serde/schema unchanged).
        assert_eq!(settings.http.bearer_token.as_deref(), Some(token));
        assert_eq!(settings, settings.clone());
        let json = serde_json::to_string(&settings.http).unwrap();
        assert!(json.contains(token), "serde output unchanged: {json}");
        let none_debug = format!("{:?}", HttpSettings::default());
        assert!(none_debug.contains("bearer_token: None"), "{none_debug}");
    }

    #[test]
    fn defaults_match_contract() {
        let settings = DesktopSettings::default();
        assert!(!settings.http.enabled);
        assert_eq!(settings.http.bind_addr, "127.0.0.1");
        assert_eq!(settings.http.port, 8790);
        assert!(!settings.http.write_enabled);
        assert!(settings.http.bearer_token.is_none());
        assert!(settings.http.tls_cert_path.is_none());
        assert!(settings.http.tls_key_path.is_none());
        assert!(!settings.http.allow_remote_without_tls);

        assert!(!settings.background.tray_resident);
        assert!(!settings.background.autostart);
        assert!(!settings.background.patrol.enabled);
        assert_eq!(
            settings.background.patrol.schedule,
            PatrolSchedule::Daily { hour: 9, minute: 0 }
        );
        assert_eq!(settings.background.patrol.scope, PatrolScope::default());
        assert!(settings.background.patrol.scope.review_expired);
        assert!(settings.background.patrol.scope.link_structure);
        assert!(settings.background.patrol.scope.index_health);
        assert!(!settings.background.patrol.notifications_paused);
        assert!(!settings.background.system_notifications);
        assert!(settings.background.in_app_notifications);
        assert!(!settings.background.include_titles_in_notifications);

        assert_eq!(settings.ui.graph_layout, "circle");
        assert!(settings.ui.graph_show_isolated);
        assert!(settings.ui.graph_show_broken);
        assert_eq!(settings.ui.graph_tag_filter, "");
        assert_eq!(settings.ui.editor_mode_default, "wysiwyg");
    }

    #[test]
    fn missing_sections_and_fields_fall_back_to_defaults() {
        let parsed: DesktopSettings =
            toml::from_str("[http]\nenabled = true\n[background.patrol]\nenabled = true\n[ui]\ngraph_layout = \"grid\"\n")
                .expect("parse partial settings");
        assert!(parsed.http.enabled);
        assert_eq!(parsed.http.port, 8790);
        assert!(parsed.background.patrol.enabled);
        assert_eq!(
            parsed.background.patrol.schedule,
            PatrolSchedule::Daily { hour: 9, minute: 0 }
        );
        assert!(parsed.background.in_app_notifications);
        assert_eq!(parsed.ui.graph_layout, "grid");
        assert_eq!(parsed.ui.editor_mode_default, "wysiwyg");
    }

    #[test]
    fn schedule_serialization_roundtrip() {
        let daily = PatrolSchedule::Daily {
            hour: 23,
            minute: 59,
        };
        let text = toml::to_string(&daily).unwrap();
        assert!(text.contains("kind = \"daily\""), "{text}");
        assert_eq!(toml::from_str::<PatrolSchedule>(&text).unwrap(), daily);

        let interval = PatrolSchedule::Interval { minutes: 15 };
        let text = toml::to_string(&interval).unwrap();
        assert!(text.contains("kind = \"interval\""), "{text}");
        assert_eq!(toml::from_str::<PatrolSchedule>(&text).unwrap(), interval);

        let json = serde_json::to_string(&interval).unwrap();
        assert_eq!(json, r#"{"kind":"interval","minutes":15}"#);
        assert_eq!(
            serde_json::from_str::<PatrolSchedule>(&json).unwrap(),
            interval
        );
    }

    #[test]
    fn load_missing_file_returns_defaults_and_save_creates_file() {
        let dir = temp_dir();
        let paths = RuntimePaths::custom(dir.path().join("config"));
        let (settings, mut raw) = load_settings(&paths.config_dir).unwrap();
        assert_eq!(settings, DesktopSettings::default());
        assert!(!paths.settings_path().exists());

        save_settings(&paths.config_dir, &mut raw, &settings).unwrap();
        assert!(paths.settings_path().is_file());
        let (reloaded, _) = load_settings(&paths.config_dir).unwrap();
        assert_eq!(reloaded, settings);
        let contents = fs::read_to_string(paths.settings_path()).unwrap();
        assert!(contents.contains("[http]"), "{contents}");
        assert!(contents.contains("port = 8790"), "{contents}");
    }

    #[test]
    fn unknown_fields_are_preserved_across_save() {
        let dir = temp_dir();
        let paths = RuntimePaths::custom(dir.path().join("config"));
        fs::create_dir_all(&paths.config_dir).unwrap();
        let original = r#"
future_top = "keep-me"

[http]
enabled = false
future_http = 7

[background]
future_bg = true

[background.patrol]
future_patrol = "x"

[background.patrol.scope]
future_scope = 42

[ui]
graph_layout = "grid"
future_ui = "hello"
"#;
        fs::write(paths.settings_path(), original).unwrap();
        let (mut settings, mut raw) = load_settings(&paths.config_dir).unwrap();
        assert_eq!(settings.ui.graph_layout, "grid");
        settings.ui.graph_layout = "circle".into();
        settings.http.bearer_token = Some("token-value-1".into());
        save_settings(&paths.config_dir, &mut raw, &settings).unwrap();

        let text = fs::read_to_string(paths.settings_path()).unwrap();
        assert!(text.contains("future_top = \"keep-me\""), "{text}");
        assert!(text.contains("future_http = 7"), "{text}");
        assert!(text.contains("future_bg = true"), "{text}");
        assert!(text.contains("future_patrol = \"x\""), "{text}");
        assert!(text.contains("future_scope = 42"), "{text}");
        assert!(text.contains("future_ui = \"hello\""), "{text}");
        assert!(text.contains("bearer_token = \"token-value-1\""), "{text}");
        assert!(text.contains("graph_layout = \"circle\""), "{text}");

        let (reloaded, _) = load_settings(&paths.config_dir).unwrap();
        assert_eq!(reloaded, settings);

        // Clearing optional values must remove them instead of leaving stale keys.
        settings.http.bearer_token = None;
        settings.http.tls_cert_path = Some("C:/cert.pem".into());
        save_settings(&paths.config_dir, &mut raw, &settings).unwrap();
        let text = fs::read_to_string(paths.settings_path()).unwrap();
        assert!(!text.contains("bearer_token"), "{text}");
        assert!(text.contains("tls_cert_path = \"C:/cert.pem\""), "{text}");
        assert!(text.contains("future_http = 7"), "{text}");
        let (reloaded, _) = load_settings(&paths.config_dir).unwrap();
        assert_eq!(reloaded, settings);
    }

    #[test]
    fn update_only_touches_its_own_config_dir_not_vault() {
        let dir = temp_dir();
        let vault = dir.path().join("vault");
        fs::create_dir_all(vault.join(".note")).unwrap();
        let vault_config = vault.join(".note").join("config.toml");
        fs::write(&vault_config, b"untouched = true\n").unwrap();
        let paths = RuntimePaths::custom(dir.path().join("config"));
        let (mut settings, mut raw) = load_settings(&paths.config_dir).unwrap();
        settings.http.bearer_token = Some("vault-must-not-see-this".into());
        save_settings(&paths.config_dir, &mut raw, &settings).unwrap();
        assert_eq!(fs::read(&vault_config).unwrap(), b"untouched = true\n");
        let vault_entries: Vec<_> = fs::read_dir(vault.join(".note")).unwrap().collect();
        assert_eq!(vault_entries.len(), 1);
        let saved = fs::read_to_string(paths.settings_path()).unwrap();
        assert!(saved.contains("vault-must-not-see-this"));
    }

    #[test]
    fn validation_rules() {
        let valid = DesktopSettings::default();
        assert!(validate_settings(&valid).is_ok());

        let mut s = valid.clone();
        s.http.enabled = true;
        assert!(
            validate_settings(&s).is_err(),
            "token required when enabled"
        );
        s.http.bearer_token = Some("   ".into());
        assert!(validate_settings(&s).is_err(), "blank token rejected");
        s.http.bearer_token = Some("secret-token-value".into());
        assert!(validate_settings(&s).is_ok());

        let mut s = valid.clone();
        s.http.port = 0;
        assert!(validate_settings(&s).is_err());

        for bad in [
            PatrolSchedule::Daily {
                hour: 24,
                minute: 0,
            },
            PatrolSchedule::Daily {
                hour: 0,
                minute: 60,
            },
            PatrolSchedule::Interval { minutes: 0 },
        ] {
            let mut s = valid.clone();
            s.background.patrol.schedule = bad;
            assert!(validate_settings(&s).is_err());
        }
        for good in [
            PatrolSchedule::Daily {
                hour: 23,
                minute: 59,
            },
            PatrolSchedule::Daily { hour: 0, minute: 0 },
            PatrolSchedule::Interval { minutes: 1 },
        ] {
            let mut s = valid.clone();
            s.background.patrol.schedule = good;
            assert!(validate_settings(&s).is_ok());
        }
    }

    #[test]
    fn validation_remote_bind_requires_tls_or_explicit_opt_in() {
        let mut s = DesktopSettings::default();
        s.http.enabled = true;
        s.http.bearer_token = Some("very-secret-token-xyz".into());
        s.http.bind_addr = "0.0.0.0".into();
        let err = validate_settings(&s).unwrap_err().to_string();
        assert!(err.contains("TLS"), "{err}");
        assert!(!err.contains("very-secret-token-xyz"), "{err}");

        s.http.allow_remote_without_tls = true;
        assert!(validate_settings(&s).is_ok());

        s.http.allow_remote_without_tls = false;
        s.http.tls_cert_path = Some("cert.pem".into());
        let err = validate_settings(&s).unwrap_err().to_string();
        assert!(err.contains("同时"), "{err}");
        s.http.tls_key_path = Some("key.pem".into());
        assert!(validate_settings(&s).is_ok());

        // Loopback variants do not need TLS.
        for addr in [
            "127.0.0.1",
            "127.8.9.10",
            "localhost",
            "LOCALHOST",
            "::1",
            "[::1]",
        ] {
            let mut s = DesktopSettings::default();
            s.http.enabled = true;
            s.http.bearer_token = Some("t".into());
            s.http.bind_addr = addr.into();
            assert!(validate_settings(&s).is_ok(), "{addr}");
        }
        for addr in ["0.0.0.0", "::", "192.168.1.20", "example.invalid"] {
            let mut s = DesktopSettings::default();
            s.http.enabled = true;
            s.http.bearer_token = Some("t".into());
            s.http.bind_addr = addr.into();
            assert!(validate_settings(&s).is_err(), "{addr}");
        }
    }

    #[test]
    fn validation_never_leaks_token_or_missing_token() {
        let mut s = DesktopSettings::default();
        s.http.port = 0;
        s.http.bearer_token = Some("super-secret-token-abc123".into());
        let err = validate_settings(&s).unwrap_err().to_string();
        assert!(!err.contains("super-secret-token-abc123"), "{err}");
        s.http.port = 8790;
        s.http.bind_addr = "0.0.0.0".into();
        let err = validate_settings(&s).unwrap_err().to_string();
        assert!(!err.contains("super-secret-token-abc123"), "{err}");
    }

    #[test]
    fn corrupt_settings_error_does_not_repeat_file_contents() {
        let dir = temp_dir();
        let paths = RuntimePaths::custom(dir.path().to_path_buf());
        fs::write(
            paths.settings_path(),
            "http = { bearer_token = \"leak-me-not-please\", enabled = notabool }\n",
        )
        .unwrap();
        let err = load_settings(&paths.config_dir).unwrap_err().to_string();
        assert!(!err.contains("leak-me-not-please"), "{err}");
        assert!(err.contains("解析本机配置文件失败"), "{err}");
    }

    #[test]
    fn failed_save_keeps_previous_file_and_leaves_no_temp_files() {
        let dir = temp_dir();
        // A directory at the target path makes the final rename fail.
        let config_dir = dir.path().join("config-as-dir");
        fs::create_dir_all(config_dir.join(SETTINGS_FILE_NAME)).unwrap();
        let mut raw = toml::Table::new();
        let settings = DesktopSettings::default();
        let err = save_settings(&config_dir, &mut raw, &settings).unwrap_err();
        assert!(err.to_string().contains("写入本机配置文件失败"), "{err}");
        assert!(raw.is_empty(), "raw document unchanged on failure");
        let leftovers: Vec<_> = fs::read_dir(&config_dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains("tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[cfg(unix)]
    #[test]
    fn settings_file_is_private_on_unix() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir();
        let config_dir = dir.path().join("config");
        let mut raw = toml::Table::new();
        let mut settings = DesktopSettings::default();
        settings.http.bearer_token = Some("token".into());
        save_settings(&config_dir, &mut raw, &settings).unwrap();
        let mode = fs::metadata(config_dir.join(SETTINGS_FILE_NAME))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
}
