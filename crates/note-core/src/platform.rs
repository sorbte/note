//! Platform-specific filesystem primitives: durable atomic replace, atomic
//! move without replacement, durable delete, and stat snapshots.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use ulid::Ulid;

use crate::fault;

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

fn write_temp_and_flush(temp: &Path, bytes: &[u8], subject: &Path) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(temp)?;
    fault::abort_at("atomic:after_temp_create", subject);
    let split = bytes.len() / 2;
    file.write_all(&bytes[..split])?;
    fault::abort_at("atomic:partial_temp", subject);
    file.write_all(&bytes[split..])?;
    fault::abort_at("atomic:before_temp_sync", subject);
    file.sync_all()?;
    Ok(())
}

/// Atomically replace (or create) a file and flush its directory where the
/// platform supports directory fsync.
pub fn atomic_replace(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if fault::fail_at("atomic:replace", target) {
        return Err(std::io::Error::other("injected I/O failure"));
    }
    fault::abort_at("atomic:before_temp", target);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = temp_sibling(target);
    if let Err(err) = write_temp_and_flush(&temp, bytes, target) {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    fault::abort_at("atomic:before_replace", target);
    let result = replace_temp(&temp, target);
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    if result.is_ok() {
        fault::abort_at("atomic:after_replace", target);
        if let Some(parent) = target.parent() {
            sync_dir_best_effort(parent);
        }
        fault::abort_at("atomic:done", target);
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
    if fault::fail_at("move:move", target) {
        return Err(std::io::Error::other("injected I/O failure"));
    }
    fault::abort_at("move:before_move", target);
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
    fault::abort_at("move:after_move", target);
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

/// Unix symlinks and Windows reparse points (including directory junctions)
/// are treated as link-like by path validation and cleanup walks.
pub(crate) fn is_link_like(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        meta.file_type().is_symlink()
            || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

/// Remove orphaned atomic-write temp files (`.note-tmp-*.tmp`) left by a
/// process killed between temp creation and cleanup. Returns the number of
/// files removed. Callers should hold the vault lock for vault/cache (or a
/// lease lock for lease-only trees) so no compliant writer is mid-replace.
/// Link-like nodes are never followed.
pub fn cleanup_orphan_temps(root: &Path) -> usize {
    fn walk(dir: &Path, removed: &mut usize) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if is_link_like(&meta) {
                continue;
            }
            if meta.is_dir() {
                // `.note` is the only hidden directory whose temp files we
                // own; skip `.git`, editor state and other hidden trees.
                if name.starts_with('.') && name != ".note" {
                    continue;
                }
                walk(&path, removed);
                continue;
            }
            if meta.is_file()
                && name.starts_with(".note-tmp-")
                && name.ends_with(".tmp")
                && fs::remove_file(&path).is_ok()
            {
                *removed += 1;
            }
        }
    }
    let mut removed = 0;
    walk(root, &mut removed);
    removed
}
