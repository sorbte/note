//! Platform-specific filesystem primitives: durable atomic replace, atomic
//! move without replacement, durable delete, and stat snapshots.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use ulid::Ulid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStat {
    pub size: u64,
    pub mtime_ns: i128,
}

pub fn stat_file(path: &Path) -> std::io::Result<Option<FileStat>> {
    match fs::metadata(path) {
        Ok(meta) => {
            if !meta.is_file() {
                return Ok(None);
            }
            let modified = meta.modified().unwrap_or(UNIX_EPOCH);
            let duration = modified
                .duration_since(UNIX_EPOCH)
                .unwrap_or(Duration::ZERO);
            Ok(Some(FileStat {
                size: meta.len(),
                mtime_ns: duration.as_nanos() as i128,
            }))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn temp_sibling(target: &Path) -> PathBuf {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!(".note-tmp-{}.tmp", Ulid::generate()))
}

fn write_temp_and_flush(temp: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

/// Atomically replace (or create) a file and flush its directory where the
/// platform supports directory fsync.
pub fn atomic_replace(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = temp_sibling(target);
    if let Err(err) = write_temp_and_flush(&temp, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    let result = replace_temp(&temp, target);
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    if result.is_ok()
        && let Some(parent) = target.parent()
    {
        sync_dir_best_effort(parent);
    }
    result
}

#[cfg(unix)]
fn replace_temp(temp: &Path, target: &Path) -> std::io::Result<()> {
    fs::rename(temp, target)
}

#[cfg(windows)]
fn replace_temp(temp: &Path, target: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(Some(0)).collect()
    }

    let temp_wide = wide(temp);
    let target_wide = wide(target);
    // MoveFileExW replaces an existing target (or creates it) and
    // MOVEFILE_WRITE_THROUGH requests that the operation is flushed before the
    // call returns. The temp file was already fsynced before this call.
    let ok = unsafe {
        MoveFileExW(
            temp_wide.as_ptr(),
            target_wide.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Atomically move a file to a path that must not already exist.
pub fn atomic_move_no_replace(source: &Path, target: &Path) -> std::io::Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::symlink_metadata(target).is_ok() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "target already exists",
        ));
    }
    #[cfg(unix)]
    {
        fs::rename(source, target)?;
        if let Some(parent) = source.parent() {
            sync_dir_best_effort(parent);
        }
        if let Some(parent) = target.parent() {
            sync_dir_best_effort(parent);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
        fn wide(path: &Path) -> Vec<u16> {
            path.as_os_str().encode_wide().chain(Some(0)).collect()
        }
        let source_wide = wide(source);
        let target_wide = wide(target);
        let ok = unsafe {
            MoveFileExW(
                source_wide.as_ptr(),
                target_wide.as_ptr(),
                MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Permanently delete a note file and flush its directory.
pub fn remove_file_durable(path: &Path) -> std::io::Result<()> {
    fs::remove_file(path)?;
    if let Some(parent) = path.parent() {
        sync_dir_best_effort(parent);
    }
    Ok(())
}

#[cfg(unix)]
pub fn sync_dir_best_effort(dir: &Path) {
    if let Ok(handle) = std::fs::File::open(dir) {
        let _ = handle.sync_all();
    }
}

#[cfg(windows)]
pub fn sync_dir_best_effort(_dir: &Path) {
    // MoveFileExW already requests MOVEFILE_WRITE_THROUGH; Rust std does not
    // expose a portable directory-handle flush, so there is nothing extra here.
}

#[cfg(not(any(unix, windows)))]
pub fn sync_dir_best_effort(_dir: &Path) {}
