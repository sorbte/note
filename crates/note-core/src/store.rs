use std::fs;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::config::VaultConfig;
use crate::error::{CoreError, Result, io_context};
use crate::links::{SourceDoc, build_source_doc};
use crate::markdown::{ParsedDocument, parse_document};
use crate::model::revision_of;
use crate::path_safety::{is_ignored_rel_path, rel_path_from, resolve_existing_note_path};

#[derive(Debug, Clone)]
pub struct LoadedNote {
    pub rel: String,
    pub full_path: PathBuf,
    pub bytes: Vec<u8>,
    pub raw: String,
    pub utf8_valid: bool,
    pub revision: String,
    pub parsed: ParsedDocument,
}

impl LoadedNote {
    pub fn source_doc(&self) -> SourceDoc {
        build_source_doc_from_parsed(&self.rel, &self.parsed)
    }
}

pub fn build_source_doc_from_parsed(rel: &str, parsed: &ParsedDocument) -> SourceDoc {
    match &parsed.note {
        Some(note) => build_source_doc(
            rel,
            Some(note.metadata.id.clone()),
            &note.metadata.title,
            &note.metadata.aliases,
            &note.body,
            false,
        ),
        None => build_source_doc(rel, None, &parsed.title_fallback, &[], &parsed.body, true),
    }
}

pub fn decode_raw(bytes: &[u8]) -> (String, bool) {
    match String::from_utf8(bytes.to_vec()) {
        Ok(text) => (text, true),
        Err(err) => (String::from_utf8_lossy(err.as_bytes()).into_owned(), false),
    }
}

pub fn parse_bytes(rel: &str, bytes: &[u8]) -> (String, bool, ParsedDocument) {
    let (raw, utf8_valid) = decode_raw(bytes);
    let stem = rel
        .rsplit('/')
        .next()
        .unwrap_or(rel)
        .strip_suffix(".md")
        .or_else(|| rel.rsplit('/').next())
        .unwrap_or(rel);
    let mut parsed = parse_document(&raw, stem, bytes);
    if !utf8_valid {
        parsed.note = None;
        parsed.body = raw.clone();
        parsed.body_start = 0;
        parsed.issues.insert(0, "file is not valid UTF-8".into());
    }
    (raw, utf8_valid, parsed)
}

pub fn load_note_by_rel(vault_root: &Path, rel: &str) -> Result<LoadedNote> {
    let (normalized, full_path) = resolve_existing_note_path(vault_root, rel)?;
    let bytes = fs::read(&full_path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            CoreError::not_found(format!("note not found: {normalized}"))
        } else {
            io_context("failed to read note", err)
        }
    })?;
    let revision = revision_of(&bytes);
    let (raw, utf8_valid, parsed) = parse_bytes(&normalized, &bytes);
    Ok(LoadedNote {
        rel: normalized,
        full_path,
        bytes,
        raw,
        utf8_valid,
        revision,
        parsed,
    })
}

/// Read a vault note directly for an already-resolved path. Used during
/// reconcile under the vault lock, so path validation has already happened.
pub fn load_note_unchecked(vault_root: &Path, rel: &str) -> std::io::Result<LoadedNote> {
    let full_path = vault_root.join(rel);
    let bytes = fs::read(&full_path)?;
    let revision = revision_of(&bytes);
    let (raw, utf8_valid, parsed) = parse_bytes(rel, &bytes);
    Ok(LoadedNote {
        rel: rel.to_string(),
        full_path,
        bytes,
        raw,
        utf8_valid,
        revision,
        parsed,
    })
}

/// Enumerate eligible Markdown notes in deterministic vault-relative order.
pub fn enumerate_note_paths(vault_root: &Path, config: &VaultConfig) -> Result<Vec<String>> {
    let walker = WalkDir::new(vault_root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            let name = entry.file_name().to_string_lossy();
            !(entry.file_type().is_dir() && name.starts_with('.'))
        });
    let mut paths = Vec::new();
    for entry in walker {
        let entry =
            entry.map_err(|err| CoreError::internal(format!("failed to scan vault: {err}")))?;
        if entry.depth() == 0 {
            continue;
        }
        let file_type = entry.file_type();
        if file_type.is_symlink() || !file_type.is_file() {
            continue;
        }
        let path = entry.path();
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !file_name.to_ascii_lowercase().ends_with(".md") {
            continue;
        }
        let Some(rel) = rel_path_from(vault_root, path) else {
            continue;
        };
        if is_ignored_rel_path(&rel, &config.ignored_paths) {
            continue;
        }
        let full = vault_root.join(&rel);
        if let Ok(canonical) = fs::canonicalize(&full) {
            if !canonical.starts_with(vault_root) {
                continue;
            }
        } else {
            continue;
        }
        paths.push(rel);
    }
    paths.sort();
    paths.dedup();
    Ok(paths)
}

pub fn canonical_vault_root(vault_root: &Path) -> Result<PathBuf> {
    let canonical = fs::canonicalize(vault_root)
        .map_err(|err| io_context("failed to resolve vault root", err))?;
    if !canonical.is_dir() {
        return Err(CoreError::invalid_input("vault path must be a directory"));
    }
    Ok(canonical)
}
