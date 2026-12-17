use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{CoreError, Result};
use crate::model::normalize_list;

const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Validate and normalize a vault-relative note path to forward-slash form.
///
/// Rejects absolute paths, `..`, hidden components, invalid portable filename
/// characters and non-`.md` targets so the same path rules hold on every OS.
pub fn normalize_note_rel_path(input: &str) -> Result<String> {
    if input.is_empty() {
        return Err(CoreError::invalid_input("path must not be empty"));
    }
    if input.contains('\0') {
        return Err(CoreError::path_outside_vault("path contains NUL"));
    }
    let replaced = input.replace('\\', "/");
    if replaced.starts_with('/') {
        return Err(CoreError::path_outside_vault(
            "absolute paths are outside the vault",
        ));
    }
    let bytes = replaced.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(CoreError::path_outside_vault(
            "drive-qualified paths are outside the vault",
        ));
    }
    if replaced.ends_with('/') {
        return Err(CoreError::invalid_input(
            "note path must name a file, not a directory",
        ));
    }
    let mut parts = Vec::new();
    for component in replaced.split('/') {
        if component.is_empty() || component == "." {
            continue;
        }
        if component == ".." {
            return Err(CoreError::path_outside_vault(
                "path traversal (`..`) is not allowed",
            ));
        }
        if component.starts_with('.') {
            return Err(CoreError::path_outside_vault(
                "hidden files and directories (including .note) are not note paths",
            ));
        }
        validate_filename_component(component)?;
        parts.push(component);
    }
    if parts.is_empty() {
        return Err(CoreError::invalid_input("path must not be empty"));
    }
    let normalized = parts.join("/");
    if !normalized.to_ascii_lowercase().ends_with(".md") {
        return Err(CoreError::invalid_input(
            "note path must end with the .md extension",
        ));
    }
    Ok(normalized)
}

fn validate_filename_component(component: &str) -> Result<()> {
    if component.ends_with('.') || component.ends_with(' ') {
        return Err(CoreError::invalid_input(
            "path components must not end with a dot or space",
        ));
    }
    for ch in component.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
            return Err(CoreError::invalid_input(format!(
                "path component contains a non-portable character: {component}"
            )));
        }
    }
    let stem = component
        .split('.')
        .next()
        .unwrap_or(component)
        .trim_end_matches([' ', '.'])
        .to_ascii_uppercase();
    if RESERVED_WINDOWS_NAMES.contains(&stem.as_str()) {
        return Err(CoreError::invalid_input(format!(
            "reserved Windows device name is not allowed: {component}"
        )));
    }
    Ok(())
}

/// Resolve an existing note path inside the vault, rejecting symlinked or
/// escaping components. The vault root must already be canonical.
pub fn resolve_existing_note_path(vault_root: &Path, rel: &str) -> Result<(String, PathBuf)> {
    let normalized = normalize_note_rel_path(rel)?;
    ensure_no_symlink_components(vault_root, &normalized)?;
    let full = vault_root.join(&normalized);
    let canonical = fs::canonicalize(&full).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            CoreError::not_found(format!("note not found: {normalized}"))
        } else {
            crate::error::io_context("failed to resolve note path", err)
        }
    })?;
    if !canonical.starts_with(vault_root) {
        return Err(CoreError::path_outside_vault(
            "resolved path is outside the vault",
        ));
    }
    if !canonical.is_file() {
        return Err(CoreError::invalid_input(format!(
            "note path is not a regular file: {normalized}"
        )));
    }
    Ok((normalized, full))
}

/// Resolve a path that may not exist yet, ensuring no existing component is a
/// symlink and that the deepest existing ancestor stays inside the vault.
pub fn resolve_new_note_path(vault_root: &Path, rel: &str) -> Result<(String, PathBuf)> {
    let normalized = normalize_note_rel_path(rel)?;
    ensure_no_symlink_components(vault_root, &normalized)?;
    let full = vault_root.join(&normalized);
    if full.exists() {
        return Err(CoreError::target_exists(format!(
            "target path already exists: {normalized}"
        )));
    }
    Ok((normalized, full))
}

fn ensure_no_symlink_components(vault_root: &Path, rel: &str) -> Result<()> {
    let mut current = vault_root.to_path_buf();
    for component in rel.split('/') {
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(meta) => {
                if is_link_like(&meta) {
                    return Err(CoreError::path_outside_vault(
                        "symlinked paths are not accepted for note operations",
                    ));
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => break,
            Err(err) => return Err(crate::error::io_context("failed to inspect path", err)),
        }
    }
    Ok(())
}

/// Unix symlinks and Windows reparse points (including directory junctions)
/// are both treated as link-like so a note cannot escape the vault through a
/// linked parent directory.
fn is_link_like(meta: &fs::Metadata) -> bool {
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

/// Whether a vault-relative path is excluded from note scanning and indexing.
pub fn is_ignored_rel_path(rel: &str, ignored_paths: &[String]) -> bool {
    let rel = rel.replace('\\', "/");
    if rel.split('/').any(|part| part.starts_with('.')) {
        return true;
    }
    for ignored in ignored_paths {
        let prefix = ignored.replace('\\', "/").trim_matches('/').to_string();
        if prefix.is_empty() {
            continue;
        }
        if rel == prefix || rel.starts_with(&format!("{prefix}/")) {
            return true;
        }
    }
    false
}

/// Canonical vault-relative POSIX path for an enumerated path.
pub fn rel_path_from(vault_root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(vault_root).ok()?;
    let parts: Option<Vec<String>> = rel
        .components()
        .map(|component| component.as_os_str().to_str().map(ToOwned::to_owned))
        .collect();
    Some(parts?.join("/"))
}

/// Human-friendly, portable default filename slug from a title.
pub fn slugify_title(title: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in title.trim().chars() {
        if ch.is_alphanumeric() || ch == '_' {
            slug.push(ch.to_lowercase().next().unwrap_or(ch));
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    let slug = slug.trim_matches('-');
    let slug: String = slug.chars().take(60).collect();
    if slug.is_empty() {
        "note".to_string()
    } else if RESERVED_WINDOWS_NAMES.contains(&slug.to_ascii_uppercase().as_str()) {
        format!("{slug}-note")
    } else {
        slug
    }
}

/// Relative POSIX path from the directory containing `from_file` to `to_file`.
pub fn relative_link_path(from_file: &str, to_file: &str) -> String {
    let from_parts: Vec<&str> = from_file.split('/').collect();
    let to_parts: Vec<&str> = to_file.split('/').collect();
    let from_dir = if from_parts.len() > 1 {
        &from_parts[..from_parts.len() - 1]
    } else {
        &[][..]
    };
    let mut common = 0;
    while common < from_dir.len()
        && common + 1 < to_parts.len()
        && from_dir[common] == to_parts[common]
    {
        common += 1;
    }
    let mut out: Vec<&str> = Vec::new();
    out.extend(std::iter::repeat_n("..", from_dir.len() - common));
    out.extend_from_slice(&to_parts[common..]);
    out.join("/")
}

/// Format a relative Markdown destination, wrapping in angle brackets when
/// whitespace or parentheses would otherwise break the inline link grammar.
pub fn format_markdown_destination(rel: &str, anchor: Option<&str>) -> String {
    let mut destination = rel.to_string();
    if let Some(anchor) = anchor
        && !anchor.is_empty()
    {
        destination.push('#');
        destination.push_str(anchor);
    }
    if destination
        .chars()
        .any(|ch| ch.is_whitespace() || matches!(ch, '(' | ')' | '<' | '>'))
    {
        format!("<{destination}>")
    } else {
        destination
    }
}

pub fn normalize_ignored_paths(paths: &[String]) -> Vec<String> {
    normalize_list(
        paths
            .iter()
            .map(|p| p.replace('\\', "/").trim_matches('/').to_string()),
    )
}
