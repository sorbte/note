//! Recursive vault file watcher with debounce.
//!
//! `notify` reports raw filesystem events on its own thread; a worker thread
//! merges relevant paths into a single [`RuntimeEvent::VaultChanged`] after a
//! quiet period (or a hard cap under continuous writes). `.note` internals,
//! cache directories, hidden files/directories and editor/atomic-write temp
//! files are ignored. Dropping or stopping the handle joins the worker.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::RuntimeEvent;
use crate::error::{Result, RuntimeError};

/// Quiet period used to merge a burst of filesystem events.
pub const DEFAULT_DEBOUNCE: Duration = Duration::from_millis(300);
/// Upper bound so continuous writes still refresh the GUI periodically.
const MAX_DEBOUNCE_DELAY: Duration = Duration::from_millis(2000);

enum WatchMessage {
    Paths(Vec<PathBuf>),
    Error(String),
    Stop,
}

#[derive(Clone, Debug)]
struct IgnoreRules {
    vault_root: PathBuf,
    cache_dir: PathBuf,
}

impl IgnoreRules {
    fn new(vault_root: &Path, cache_dir: &Path) -> Self {
        let cache_dir = if cache_dir.is_absolute() {
            cache_dir.to_path_buf()
        } else {
            vault_root.join(cache_dir)
        };
        Self {
            vault_root: vault_root.to_path_buf(),
            cache_dir,
        }
    }

    fn relative<'a>(&self, path: &'a Path) -> Option<std::borrow::Cow<'a, Path>> {
        if let Ok(rel) = path.strip_prefix(&self.vault_root) {
            return Some(std::borrow::Cow::Borrowed(rel));
        }
        // Windows canonical paths carry a `\\?\` prefix; event paths may or may
        // not use it, so fall back to a normalized textual comparison.
        #[cfg(windows)]
        {
            let root = normalize_windows(&self.vault_root.to_string_lossy());
            let full = normalize_windows(&path.to_string_lossy());
            let prefix = format!("{root}\\");
            if let Some(rest) = full.strip_prefix(&prefix) {
                return Some(std::borrow::Cow::Owned(PathBuf::from(rest)));
            }
        }
        None
    }

    fn ignores(&self, path: &Path) -> bool {
        if is_under(path, &self.cache_dir) {
            return true;
        }
        let Some(rel) = self.relative(path) else {
            return true;
        };
        if rel.as_os_str().is_empty() {
            return true;
        }
        for component in rel.components() {
            let Component::Normal(name) = component else {
                return true;
            };
            let name = name.to_string_lossy();
            // Hidden entries cover `.note`, `.git`, `.obsidian`, `.note-tmp-*`
            // and common editor swap/backup files.
            if name.starts_with('.') {
                return true;
            }
            if name.starts_with("~$")
                || name.ends_with('~')
                || name.ends_with(".swp")
                || name.ends_with(".tmp")
            {
                return true;
            }
        }
        false
    }
}

#[cfg(windows)]
fn is_under(path: &Path, base: &Path) -> bool {
    if path.starts_with(base) {
        return true;
    }
    let base_normalized = normalize_windows(&base.to_string_lossy());
    let base = base_normalized.trim_end_matches('\\');
    let path = normalize_windows(&path.to_string_lossy());
    path == base || path.starts_with(&format!("{base}\\"))
}

#[cfg(not(windows))]
fn is_under(path: &Path, base: &Path) -> bool {
    path.starts_with(base)
}

#[cfg(windows)]
fn normalize_windows(text: &str) -> String {
    let stripped = text.strip_prefix(r"\\?\").unwrap_or(text);
    stripped.replace('/', "\\").to_lowercase()
}

/// Handle owning the OS watcher and its debounce thread.
pub struct WatcherHandle {
    stop: Arc<AtomicBool>,
    tx: Sender<WatchMessage>,
    watcher: Option<RecommendedWatcher>,
    thread: Option<JoinHandle<()>>,
}

impl WatcherHandle {
    /// Stop watching and join the worker. Idempotent.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Drop the OS watcher first so no further callbacks queue messages.
        if let Some(watcher) = self.watcher.take() {
            drop(watcher);
        }
        let _ = self.tx.send(WatchMessage::Stop);
        if let Some(thread) = self.thread.take()
            && thread.thread().id() != thread::current().id()
        {
            let _ = thread.join();
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.thread
            .as_ref()
            .is_none_or(|thread| thread.is_finished())
    }
}

impl Drop for WatcherHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Start a recursive watcher on `vault_root`. Events are delivered through
/// `on_event` from a background worker thread.
pub fn spawn_watcher<F>(
    vault_root: &Path,
    cache_dir: &Path,
    debounce: Duration,
    on_event: F,
) -> Result<WatcherHandle>
where
    F: Fn(RuntimeEvent) + Send + 'static,
{
    let rules = IgnoreRules::new(vault_root, cache_dir);
    let (tx, rx) = mpsc::channel::<WatchMessage>();
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    let worker_rules = rules.clone();
    let thread = thread::Builder::new()
        .name("note-runtime-watcher".into())
        .spawn(move || worker_loop(worker_rules, rx, debounce, worker_stop, on_event))
        .map_err(|err| RuntimeError::new(format!("启动文件监听线程失败：{err}")))?;

    let callback_tx = tx.clone();
    let fallback_path = vault_root.to_path_buf();
    let watcher_result = (|| -> notify::Result<RecommendedWatcher> {
        let mut watcher =
            notify::recommended_watcher(move |result: notify::Result<Event>| match result {
                Ok(event) => {
                    if matches!(event.kind, EventKind::Access(_)) {
                        return;
                    }
                    let paths = if event.paths.is_empty() {
                        vec![fallback_path.clone()]
                    } else {
                        event.paths.clone()
                    };
                    let _ = callback_tx.send(WatchMessage::Paths(paths));
                }
                Err(err) => {
                    let _ = callback_tx.send(WatchMessage::Error(err.to_string()));
                }
            })?;
        watcher.watch(vault_root, RecursiveMode::Recursive)?;
        Ok(watcher)
    })();

    match watcher_result {
        Ok(watcher) => Ok(WatcherHandle {
            stop,
            tx,
            watcher: Some(watcher),
            thread: Some(thread),
        }),
        Err(err) => {
            stop.store(true, Ordering::SeqCst);
            let _ = tx.send(WatchMessage::Stop);
            let _ = thread.join();
            Err(RuntimeError::new(format!(
                "启动 vault 文件监听失败（{}）：{err}",
                vault_root.display()
            )))
        }
    }
}

fn worker_loop<F>(
    rules: IgnoreRules,
    rx: Receiver<WatchMessage>,
    debounce: Duration,
    stop: Arc<AtomicBool>,
    on_event: F,
) where
    F: Fn(RuntimeEvent),
{
    let mut pending = false;
    let mut first_at: Option<Instant> = None;
    let mut last_at = Instant::now();
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let message = if pending {
            let quiet_left = debounce.saturating_sub(last_at.elapsed());
            let cap_left = MAX_DEBOUNCE_DELAY.saturating_sub(
                first_at
                    .map(|instant| instant.elapsed())
                    .unwrap_or_default(),
            );
            let wait = quiet_left.min(cap_left);
            if wait.is_zero() {
                on_event(RuntimeEvent::VaultChanged);
                pending = false;
                first_at = None;
                continue;
            }
            match rx.recv_timeout(wait) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => {
                    on_event(RuntimeEvent::VaultChanged);
                    pending = false;
                    first_at = None;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(message) => message,
                Err(_) => break,
            }
        };
        match message {
            WatchMessage::Stop => break,
            WatchMessage::Error(message) => on_event(RuntimeEvent::Error {
                source: "watcher".into(),
                message,
            }),
            WatchMessage::Paths(paths) => {
                if paths.iter().any(|path| !rules.ignores(path)) {
                    let now = Instant::now();
                    if !pending {
                        pending = true;
                        first_at = Some(now);
                    }
                    last_at = now;
                    if first_at.is_some_and(|instant| instant.elapsed() >= MAX_DEBOUNCE_DELAY) {
                        on_event(RuntimeEvent::VaultChanged);
                        pending = false;
                        first_at = None;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::mpsc::RecvTimeoutError;

    fn spawn_for(
        vault: &Path,
        cache: &Path,
        debounce_ms: u64,
    ) -> (WatcherHandle, Receiver<RuntimeEvent>) {
        let (tx, rx) = mpsc::channel::<RuntimeEvent>();
        let handle = spawn_watcher(
            vault,
            cache,
            Duration::from_millis(debounce_ms),
            move |event| {
                let _ = tx.send(event);
            },
        )
        .expect("watcher starts");
        (handle, rx)
    }

    #[test]
    fn write_inside_vault_emits_change() {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("vault");
        let cache = dir.path().join("cache");
        fs::create_dir_all(vault.join("notes")).unwrap();
        fs::create_dir_all(&cache).unwrap();
        let (mut handle, rx) = spawn_for(&vault, &cache, 250);

        let note = vault.join("notes").join("alpha.md");
        for index in 0..5 {
            fs::write(&note, format!("# alpha {index}\n")).unwrap();
            thread::sleep(Duration::from_millis(5));
        }

        let first = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("change event arrives");
        assert!(matches!(first, RuntimeEvent::VaultChanged), "{first:?}");
        // Real OS watcher backends (notably macOS FSEvents) may deliver a
        // single logical burst as multiple late batches; the real-backend test
        // only requires delivery. Burst coalescing is asserted deterministically
        // on the debounce worker below without OS event timing in the picture.
        thread::sleep(Duration::from_millis(700));
        while let Ok(event) = rx.try_recv() {
            assert!(
                matches!(event, RuntimeEvent::VaultChanged),
                "unexpected event after write: {event:?}"
            );
        }
        handle.stop();
    }

    #[test]
    fn worker_coalesces_burst_into_single_debounced_event() {
        let root = std::env::temp_dir().join("note-watcher-worker-burst-vault");
        let cache = root.join(".note-cache");
        let rules = IgnoreRules::new(&root, &cache);
        let note = root.join("notes").join("alpha.md");
        let (message_tx, message_rx) = mpsc::channel::<WatchMessage>();
        let (event_tx, event_rx) = mpsc::channel::<RuntimeEvent>();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            worker_loop(
                rules,
                message_rx,
                Duration::from_millis(120),
                worker_stop,
                move |event| {
                    let _ = event_tx.send(event);
                },
            );
        });

        // Burst of relevant path messages, all inside one quiet period.
        for _ in 0..5 {
            message_tx
                .send(WatchMessage::Paths(vec![note.clone()]))
                .expect("worker receives burst");
            thread::sleep(Duration::from_millis(5));
        }
        let first = event_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("debounced event arrives");
        assert!(matches!(first, RuntimeEvent::VaultChanged), "{first:?}");
        // No follow-up event is generated for the already-consumed burst.
        match event_rx.recv_timeout(Duration::from_millis(300)) {
            Err(RecvTimeoutError::Timeout) => {}
            other => panic!("debounced burst must emit exactly one event, got {other:?}"),
        }

        stop.store(true, Ordering::SeqCst);
        let _ = message_tx.send(WatchMessage::Stop);
        thread.join().expect("watcher worker exits");
    }

    #[test]
    fn dot_note_cache_and_temp_writes_are_ignored_by_worker() {
        // Drive the debounce worker with raw path messages instead of real OS
        // events. macOS FSEvents may coalesce a child write into a directory
        // path and deliver late batches; strict "no event" assertions belong
        // on this deterministic boundary, while the real-backend test above
        // only requires that a relevant write is eventually delivered.
        let root = std::env::temp_dir().join("note-watcher-worker-ignore-vault");
        let cache = root.join("cache");
        let rules = IgnoreRules::new(&root, &cache);
        let ignored_paths = vec![
            root.join(".note/config.toml"),
            root.join(".note/state.json"),
            root.join(".note/.note-tmp-123.tmp"),
            cache.join("index.bin"),
            root.join("notes/.note-tmp-abc.tmp"),
        ];
        let real_note = root.join("notes/real.md");
        let (message_tx, message_rx) = mpsc::channel::<WatchMessage>();
        let (event_tx, event_rx) = mpsc::channel::<RuntimeEvent>();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            worker_loop(
                rules,
                message_rx,
                Duration::from_millis(80),
                worker_stop,
                move |event| {
                    let _ = event_tx.send(event);
                },
            );
        });

        message_tx
            .send(WatchMessage::Paths(ignored_paths))
            .expect("worker receives ignored paths");
        match event_rx.recv_timeout(Duration::from_millis(350)) {
            Err(RecvTimeoutError::Timeout) => {}
            other => panic!("ignored paths must not emit events, got {other:?}"),
        }

        // A real note path still produces one debounced change afterwards.
        message_tx
            .send(WatchMessage::Paths(vec![real_note]))
            .expect("worker receives real path");
        let event = event_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("real path emits event");
        assert!(matches!(event, RuntimeEvent::VaultChanged), "{event:?}");

        stop.store(true, Ordering::SeqCst);
        let _ = message_tx.send(WatchMessage::Stop);
        thread.join().expect("watcher worker exits");
    }

    #[test]
    fn ignore_rules_cover_known_paths() {
        let root = Path::new("/vault");
        let cache = Path::new("/vault/.cache-dir");
        let rules = IgnoreRules::new(root, cache);
        assert!(rules.ignores(Path::new("/vault/.note/config.toml")));
        assert!(rules.ignores(Path::new("/vault/.git/index")));
        assert!(rules.ignores(Path::new("/vault/notes/.note-tmp-1.tmp")));
        assert!(rules.ignores(Path::new("/vault/.cache-dir/index.bin")));
        assert!(rules.ignores(Path::new("/vault/notes/~$draft.docx")));
        assert!(rules.ignores(Path::new("/elsewhere/notes/a.md")));
        assert!(!rules.ignores(Path::new("/vault/notes/a.md")));
        assert!(!rules.ignores(Path::new("/vault/assets/pic.png")));
        #[cfg(unix)]
        assert!(rules.ignores(Path::new("/vault/.note")));
    }
}
