#![allow(dead_code)]

//! Shared integration-test helpers for note-runtime. No real desktop
//! notification, login-item registration or network access is used.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use note_core::NoteService;
use note_core::clock::{Clock, FixedClock, SystemClock};
use note_core::model::{Actor, CreateInput};
use note_runtime::DesktopRuntime;
use note_runtime::autostart::AutostartBackend;
use note_runtime::notifier::SystemNotifier;
use note_runtime::settings::{
    BackgroundSettings, DesktopSettings, HttpSettings, PatrolSchedule, RuntimePaths,
};
use tempfile::TempDir;

pub const FIXED_NOW: &str = "2026-06-15T10:00:00Z";

/// Fake system notifier recording every attempt and allowing injected
/// failures. Never touches a real desktop notification service.
#[derive(Default)]
pub struct FakeNotifier {
    pub attempts: Mutex<Vec<(String, String)>>,
    pub delivered: Mutex<Vec<(String, String)>>,
    pub failure: Mutex<Option<String>>,
}

impl FakeNotifier {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn set_failure(&self, message: Option<&str>) {
        *self.failure.lock().unwrap() = message.map(ToOwned::to_owned);
    }

    pub fn attempts(&self) -> Vec<(String, String)> {
        self.attempts.lock().unwrap().clone()
    }

    pub fn delivered(&self) -> Vec<(String, String)> {
        self.delivered.lock().unwrap().clone()
    }

    pub fn clear(&self) {
        self.attempts.lock().unwrap().clear();
        self.delivered.lock().unwrap().clear();
    }
}

impl SystemNotifier for FakeNotifier {
    fn notify(&self, title: &str, body: &str) -> std::result::Result<(), String> {
        self.attempts
            .lock()
            .unwrap()
            .push((title.to_string(), body.to_string()));
        if let Some(message) = self.failure.lock().unwrap().clone() {
            return Err(message);
        }
        self.delivered
            .lock()
            .unwrap()
            .push((title.to_string(), body.to_string()));
        Ok(())
    }
}

/// Fake login-item backend recording set_enabled calls and allowing injected
/// failures. Real login items are never touched by tests.
#[derive(Default)]
pub struct FakeAutostart {
    pub calls: Mutex<Vec<bool>>,
    pub enabled: AtomicBool,
    pub failure: Mutex<Option<String>>,
}

impl FakeAutostart {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn set_failure(&self, message: Option<&str>) {
        *self.failure.lock().unwrap() = message.map(ToOwned::to_owned);
    }

    pub fn calls(&self) -> Vec<bool> {
        self.calls.lock().unwrap().clone()
    }

    pub fn clear_calls(&self) {
        self.calls.lock().unwrap().clear();
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }
}

impl AutostartBackend for FakeAutostart {
    fn set_enabled(&self, enabled: bool) -> std::result::Result<(), String> {
        self.calls.lock().unwrap().push(enabled);
        if let Some(message) = self.failure.lock().unwrap().clone() {
            return Err(message);
        }
        self.enabled.store(enabled, Ordering::SeqCst);
        Ok(())
    }

    fn is_enabled(&self) -> std::result::Result<bool, String> {
        Ok(self.is_enabled())
    }
}

/// Temporary vault + cache + config dir with deterministic fixed clock.
pub struct TestEnv {
    pub dir: TempDir,
    pub vault: PathBuf,
    pub cache: PathBuf,
    pub paths: RuntimePaths,
    pub note: NoteService,
    pub notifier: Arc<FakeNotifier>,
    pub autostart: Arc<FakeAutostart>,
}

impl TestEnv {
    /// Fixed service clock at 2026-06-15T10:00:00Z, vault timezone UTC.
    pub fn new() -> Self {
        Self::build(true)
    }

    /// Real system clock (used for scheduler-thread tests).
    pub fn with_system_clock() -> Self {
        Self::build(false)
    }

    fn build(fixed: bool) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let vault = dir.path().join("vault");
        let cache = dir.path().join("cache");
        NoteService::init(&vault, Some("UTC".to_string()), Some(cache.clone()))
            .expect("init vault");
        let clock: Arc<dyn Clock> = if fixed {
            Arc::new(FixedClock::from_rfc3339(FIXED_NOW).expect("fixed time"))
        } else {
            Arc::new(SystemClock)
        };
        let note = NoteService::open(&vault, Some(cache.clone()), clock).expect("open vault");
        let paths = RuntimePaths::custom(dir.path().join("config"));
        Self {
            dir,
            vault,
            cache,
            paths,
            note,
            notifier: FakeNotifier::new(),
            autostart: FakeAutostart::new(),
        }
    }

    pub fn runtime(&self) -> DesktopRuntime {
        DesktopRuntime::with_backends(
            self.note.clone(),
            self.paths.clone(),
            self.notifier.clone(),
            self.autostart.clone(),
        )
        .expect("runtime starts")
    }

    /// Create a note using the test service clock (Actor::Human) and return its id.
    pub fn add_note(&self, title: &str, body: &str) -> String {
        self.add_note_with(title, body, |_| {})
    }

    pub fn add_note_with<F>(&self, title: &str, body: &str, configure: F) -> String
    where
        F: FnOnce(&mut CreateInput),
    {
        let mut input = CreateInput {
            title: title.to_string(),
            body: body.to_string(),
            ..CreateInput::default()
        };
        configure(&mut input);
        let created = self.note.create(input, Actor::Human).expect("create note");
        created.note.id
    }

    /// Read a note's raw bytes by id via the vault path.
    pub fn note_file(&self, id: &str) -> PathBuf {
        let read = self.note.read_by_id(id).expect("read note");
        self.vault.join(read.path)
    }

    pub fn config_file(&self) -> PathBuf {
        self.paths.settings_path()
    }

    pub fn settings_on_disk(&self) -> DesktopSettings {
        let text = fs::read_to_string(self.config_file()).expect("settings file exists");
        toml::from_str(&text).expect("settings parse")
    }

    /// Every regular file under the vault (including `.note`), relative path ->
    /// bytes. Used to prove patrol/export/settings never touch vault files.
    pub fn vault_snapshot(&self) -> BTreeMap<String, Vec<u8>> {
        snapshot_tree(&self.vault)
    }
}

pub fn snapshot_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .expect("read dir")
            .filter_map(|entry| entry.ok())
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).expect("metadata");
            if meta.is_dir() {
                walk(root, &path, out);
            } else if meta.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .expect("prefix")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, fs::read(&path).expect("read file"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// Enable/disable HTTP while keeping other defaults.
pub fn http_enabled(port: u16, token: &str, write_enabled: bool) -> DesktopSettings {
    let mut settings = DesktopSettings::default();
    settings.http.enabled = true;
    settings.http.port = port;
    settings.http.bearer_token = Some(token.to_string());
    settings.http.write_enabled = write_enabled;
    settings
}

/// Enable patrol with a schedule and default scope.
pub fn patrol_enabled(schedule: PatrolSchedule) -> DesktopSettings {
    let mut settings = DesktopSettings::default();
    settings.background.patrol.enabled = true;
    settings.background.patrol.schedule = schedule;
    settings
}

pub fn background(settings: &mut DesktopSettings) -> &mut BackgroundSettings {
    &mut settings.background
}

pub fn http(settings: &mut DesktopSettings) -> &mut HttpSettings {
    &mut settings.http
}

/// Bind port 0 to discover a currently free loopback port.
pub fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
    listener.local_addr().expect("local addr").port()
}

/// Wait until `check` returns true or the timeout elapses.
pub fn wait_until<F: FnMut() -> bool>(timeout: Duration, mut check: F) -> bool {
    let start = Instant::now();
    loop {
        if check() {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Minimal HTTP/1.1 client using raw TCP (no extra dependency) for real
/// requests against the hosted MCP server. Sends `Connection: close` and reads
/// to EOF, decoding chunked bodies if present.
pub fn http_request(
    addr: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> std::io::Result<(u16, String)> {
    let mut stream = TcpStream::connect(addr)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(body) = body {
        request.push_str("Content-Type: application/json\r\n");
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
        request.push_str("\r\n");
        request.push_str(body);
    } else {
        request.push_str("\r\n");
    }
    stream.write_all(request.as_bytes())?;
    stream.flush()?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    let decoded = if head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        decode_chunked(body)
    } else {
        body.to_string()
    };
    Ok((status, decoded))
}

fn decode_chunked(mut body: &str) -> String {
    let mut out = String::new();
    while let Some((size_line, rest)) = body.split_once("\r\n") {
        let size = usize::from_str_radix(size_line.trim().split(';').next().unwrap_or("0"), 16)
            .unwrap_or(0);
        if size == 0 {
            break;
        }
        if rest.len() < size {
            out.push_str(rest);
            break;
        }
        out.push_str(&rest[..size]);
        body = rest.get(size + 2..).unwrap_or("");
    }
    out
}

/// POST a JSON-RPC message to `/mcp`, returning (HTTP status, raw response body).
pub fn post_mcp(
    addr: &str,
    token: Option<&str>,
    payload: &serde_json::Value,
) -> std::io::Result<(u16, String)> {
    let body = serde_json::to_string(payload).expect("serialize json");
    match token {
        Some(token) => {
            let authorization = format!("Bearer {token}");
            http_request(
                addr,
                "POST",
                "/mcp",
                &[("Authorization", authorization.as_str())],
                Some(&body),
            )
        }
        None => http_request(addr, "POST", "/mcp", &[], Some(&body)),
    }
}

/// `tools/call` payload for `note_create`.
pub fn create_payload(title: &str, body: &str) -> serde_json::Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "note_create",
            "arguments": { "title": title, "body": body }
        }
    })
}

/// Assert that connecting to `addr` fails (server stopped / port released).
pub fn assert_connection_refused(addr: &str) {
    if TcpStream::connect(addr).is_ok() {
        panic!("expected connection to {addr} to fail");
    }
}
