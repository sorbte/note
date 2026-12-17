use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant};

use fs4::fs_std::FileExt;

use crate::error::{CoreError, Result, io_context};

static PROCESS_LOCKS: OnceLock<Mutex<HashMap<PathBuf, &'static Mutex<()>>>> = OnceLock::new();

fn process_mutex(key: &Path) -> &'static Mutex<()> {
    let map_mutex = PROCESS_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = map_mutex.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(existing) = map.get(key) {
        return existing;
    }
    // One tiny leaked mutex per vault path per process is intentional: this
    // lets the lock guard own a 'static MutexGuard without a self-referential
    // struct or unsafe code.
    let leaked: &'static Mutex<()> = Box::leak(Box::new(Mutex::new(())));
    map.insert(key.to_path_buf(), leaked);
    leaked
}

pub fn vault_lock_path(vault_root: &Path) -> PathBuf {
    vault_root.join(".note").join("locks").join("vault.lock")
}

/// Short-lived advisory vault lock: in-process mutex first, then a
/// cross-process file lock at `<vault>/.note/locks/vault.lock`.
pub struct VaultLock {
    _process_guard: MutexGuard<'static, ()>,
    file: File,
}

impl VaultLock {
    pub fn acquire(vault_root: &Path, timeout_ms: u64) -> Result<Self> {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1));
        let mutex = process_mutex(vault_root);
        // Timed in-process acquisition: a second thread in this process must
        // observe BUSY after the timeout, not block forever on the Mutex.
        let process_guard = loop {
            match mutex.try_lock() {
                Ok(guard) => break guard,
                Err(TryLockError::Poisoned(poisoned)) => break poisoned.into_inner(),
                Err(TryLockError::WouldBlock) => {
                    if Instant::now() >= deadline {
                        return Err(CoreError::busy(
                            "vault is busy (another note operation in this process holds the write lock); retry with backoff",
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        };
        let lock_path = vault_lock_path(vault_root);
        if let Some(parent) = lock_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| io_context("failed to create lock dir", err))?;
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|err| io_context("failed to open vault lock file", err))?;
        loop {
            match file.try_lock_exclusive() {
                Ok(true) => {
                    return Ok(Self {
                        _process_guard: process_guard,
                        file,
                    });
                }
                Ok(false) => {}
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(err) => {
                    return Err(io_context("failed to acquire vault lock", err));
                }
            }
            if Instant::now() >= deadline {
                return Err(CoreError::busy(
                    "vault is busy (another note process holds the write lock); retry with backoff",
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for VaultLock {
    fn drop(&mut self) {
        // File lock releases before the in-process mutex guard drops.
        let _ = FileExt::unlock(&self.file);
    }
}
