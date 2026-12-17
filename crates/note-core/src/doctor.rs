use std::collections::{BTreeSet, HashMap, HashSet};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::index::{FORMAT_VERSION, open_current_cache, reconcile_locked};
use crate::lease::{LeaseSummary, all_active_summaries};
use crate::links::{
    DiagnosticKind, LinkDiagnostic, LinkGraph, build_link_graph, extract_attachment_refs,
};
use crate::model::{
    FreshnessStatus, TrustInvalidReason, TrustState, assess_trust, evaluate_freshness,
};
use crate::service::NoteService;
use crate::store::{LoadedNote, enumerate_note_paths, load_note_unchecked};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorIssue {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DoctorSummary {
    pub issues: usize,
    pub unmanaged: usize,
    pub duplicate_ids: usize,
    pub broken_links: usize,
    pub broken_attachments: usize,
    pub ambiguous_links: usize,
    pub missing_blocks: usize,
    pub duplicate_block_ids: usize,
    pub missing_headings: usize,
    pub embed_cycles: usize,
    pub invalid_superseded_by: usize,
    pub expired: usize,
    pub review_due: usize,
    pub unverified: usize,
    pub untrusted: usize,
    pub trust_invalidated: usize,
    pub active_leases: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorCacheStatus {
    pub available: bool,
    pub cache_dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub documents: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_entries: Option<usize>,
    pub format_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub today: NaiveDate,
    pub vault: String,
    pub strict_hash: bool,
    pub cache: DoctorCacheStatus,
    pub summary: DoctorSummary,
    #[serde(default)]
    pub issues: Vec<DoctorIssue>,
    #[serde(default)]
    pub unverified_paths: Vec<String>,
    #[serde(default)]
    pub review_due_paths: Vec<String>,
    #[serde(default)]
    pub expired_paths: Vec<String>,
    #[serde(default)]
    pub inactive_paths: Vec<String>,
    #[serde(default)]
    pub untrusted_paths: Vec<String>,
    #[serde(default)]
    pub trust_invalidated_paths: Vec<String>,
    #[serde(default)]
    pub active_leases: Vec<LeaseSummary>,
}

fn issue(kind: &str, path: Option<&str>, id: Option<&str>, message: String) -> DoctorIssue {
    DoctorIssue {
        kind: kind.to_string(),
        path: path.map(ToOwned::to_owned),
        id: id.map(ToOwned::to_owned),
        message,
    }
}

fn link_diagnostic_issue(diagnostic: &LinkDiagnostic) -> DoctorIssue {
    let kind = match diagnostic.kind {
        DiagnosticKind::DuplicateBlockId => "duplicate_block_id",
        DiagnosticKind::MissingTarget => "broken_link",
        DiagnosticKind::AmbiguousLink => "ambiguous_link",
        DiagnosticKind::MissingBlock => "missing_block",
        DiagnosticKind::AmbiguousBlock => "ambiguous_block",
        DiagnosticKind::MissingHeading => "missing_heading",
        DiagnosticKind::AmbiguousHeading => "ambiguous_heading",
        DiagnosticKind::EmbedCycle => "embed_cycle",
    };
    DoctorIssue {
        kind: kind.to_string(),
        path: diagnostic.source_path.clone(),
        id: None,
        message: diagnostic.message.clone(),
    }
}

/// Collect diagnostics from source files, cache and leases. This never writes
/// Markdown; it may reconcile/rebuild the derived cache.
pub fn run_doctor(note: &NoteService, strict_hash: bool) -> Result<DoctorReport> {
    let guard = note.lock()?;
    let today = note.today()?;
    let now = note.now();
    let reconcile_result =
        reconcile_locked(&note.vault_root, &note.cache_dir, &note.config, strict_hash);
    let mut issues: Vec<DoctorIssue> = Vec::new();
    let cache = match &reconcile_result {
        Ok(outcome) => {
            let (documents, manifest_entries) = match open_current_cache(&note.cache_dir) {
                Some(current) => {
                    let documents =
                        current.opened.index.reader_builder().try_into().ok().map(
                            |reader: tantivy::IndexReader| reader.searcher().num_docs() as usize,
                        );
                    (documents, Some(current.manifest.len()))
                }
                None => (None, None),
            };
            DoctorCacheStatus {
                available: true,
                cache_dir: note.cache_dir.to_string_lossy().into_owned(),
                generation: Some(outcome.generation.clone()),
                documents,
                manifest_entries,
                format_version: FORMAT_VERSION.to_string(),
                error: None,
            }
        }
        Err(err) => {
            issues.push(issue(
                "index_unavailable",
                None,
                None,
                format!("search cache unavailable: {}", err.message),
            ));
            DoctorCacheStatus {
                available: false,
                cache_dir: note.cache_dir.to_string_lossy().into_owned(),
                generation: None,
                documents: None,
                manifest_entries: None,
                format_version: FORMAT_VERSION.to_string(),
                error: Some(err.message.clone()),
            }
        }
    };

    // Always scan source truth directly so doctor still reports note issues
    // even when the cache cannot be built.
    let paths = enumerate_note_paths(&note.vault_root, &note.config)?;
    let mut loaded_notes: Vec<LoadedNote> = Vec::new();
    for rel in &paths {
        match load_note_unchecked(&note.vault_root, rel) {
            Ok(loaded) => loaded_notes.push(loaded),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => {
                issues.push(issue(
                    "unreadable_note",
                    Some(rel),
                    None,
                    format!("failed to read note: {}", err.kind()),
                ));
            }
        }
    }
    let _ = &guard;

    let sources: Vec<_> = loaded_notes.iter().map(|note| note.source_doc()).collect();
    let graph: LinkGraph = build_link_graph(&sources);
    for diagnostic in &graph.diagnostics {
        issues.push(link_diagnostic_issue(diagnostic));
    }

    let mut summary = DoctorSummary {
        embed_cycles: graph
            .diagnostics
            .iter()
            .filter(|diag| diag.kind == DiagnosticKind::EmbedCycle)
            .count(),
        broken_links: graph
            .diagnostics
            .iter()
            .filter(|diag| diag.kind == DiagnosticKind::MissingTarget)
            .count(),
        ambiguous_links: graph
            .diagnostics
            .iter()
            .filter(|diag| diag.kind == DiagnosticKind::AmbiguousLink)
            .count(),
        missing_blocks: graph
            .diagnostics
            .iter()
            .filter(|diag| {
                matches!(
                    diag.kind,
                    DiagnosticKind::MissingBlock | DiagnosticKind::AmbiguousBlock
                )
            })
            .count(),
        duplicate_block_ids: graph
            .diagnostics
            .iter()
            .filter(|diag| diag.kind == DiagnosticKind::DuplicateBlockId)
            .count(),
        missing_headings: graph
            .diagnostics
            .iter()
            .filter(|diag| {
                matches!(
                    diag.kind,
                    DiagnosticKind::MissingHeading | DiagnosticKind::AmbiguousHeading
                )
            })
            .count(),
        ..DoctorSummary::default()
    };

    // IDs, frontmatter, trust and freshness.
    let mut by_id: HashMap<String, Vec<&LoadedNote>> = HashMap::new();
    let mut untrusted_paths = Vec::new();
    let mut trust_invalidated_paths = Vec::new();
    let mut unverified_paths = Vec::new();
    let mut review_due_paths = Vec::new();
    let mut expired_paths = Vec::new();
    let mut inactive_paths = Vec::new();
    for loaded in &loaded_notes {
        let Some(note) = loaded.parsed.note.as_ref() else {
            summary.unmanaged += 1;
            issues.push(issue(
                "unmanaged",
                Some(&loaded.rel),
                None,
                format!(
                    "note is not managed ({}); frontmatter/id must be fixed before MCP can update it",
                    if loaded.parsed.issues.is_empty() {
                        "missing valid frontmatter".to_string()
                    } else {
                        loaded.parsed.issues.join("; ")
                    }
                ),
            ));
            continue;
        };
        by_id
            .entry(note.metadata.id.clone())
            .or_default()
            .push(loaded);
        let freshness = evaluate_freshness(&note.metadata, today);
        match freshness.status {
            FreshnessStatus::Unverified => {
                summary.unverified += 1;
                unverified_paths.push(loaded.rel.clone());
            }
            FreshnessStatus::ReviewDue => {
                summary.review_due += 1;
                review_due_paths.push(loaded.rel.clone());
            }
            FreshnessStatus::Expired => {
                summary.expired += 1;
                expired_paths.push(loaded.rel.clone());
            }
            FreshnessStatus::Inactive => {
                inactive_paths.push(loaded.rel.clone());
            }
            FreshnessStatus::Fresh => {}
        }
        let trust = assess_trust(&note.metadata, &note.body);
        if trust.effective != TrustState::Trusted {
            if trust.declared == TrustState::Trusted {
                summary.trust_invalidated += 1;
                trust_invalidated_paths.push(loaded.rel.clone());
                let detail = match trust.invalid_reason {
                    Some(TrustInvalidReason::BodyChanged) => {
                        "body digest no longer matches the trust review"
                    }
                    Some(TrustInvalidReason::ReviewFieldsMissing) => {
                        "trust review fields are incomplete"
                    }
                    None => "trust is not effective",
                };
                issues.push(issue(
                    "trust_invalidated",
                    Some(&loaded.rel),
                    Some(&note.metadata.id),
                    format!("declared trusted but invalidated: {detail}"),
                ));
            } else {
                summary.untrusted += 1;
                untrusted_paths.push(loaded.rel.clone());
            }
        }
    }
    // Relative attachment references are not graph edges, but moving a note
    // can silently break `![x](../assets/pic.png)` style targets. Report them
    // without modifying Markdown; attachments are never moved automatically.
    for loaded in &loaded_notes {
        let body = loaded
            .parsed
            .note
            .as_ref()
            .map(|note| note.body.as_str())
            .unwrap_or(loaded.parsed.body.as_str());
        let id = loaded
            .parsed
            .note
            .as_ref()
            .map(|note| note.metadata.id.as_str());
        for attachment in extract_attachment_refs(&loaded.rel, body) {
            let problem = if attachment.escapes_vault {
                Some((
                    "attachment_outside_vault",
                    "resolves outside the vault or is not a local relative path",
                ))
            } else {
                match attachment.resolved_path.as_deref() {
                    Some(resolved) => {
                        let full = note.vault_root.join(resolved);
                        match std::fs::symlink_metadata(&full) {
                            Ok(meta) if meta.file_type().is_file() => None,
                            _ => Some((
                                "broken_attachment",
                                "does not resolve to an existing regular file inside the vault",
                            )),
                        }
                    }
                    None => Some((
                        "broken_attachment",
                        "could not be resolved as a vault-relative path",
                    )),
                }
            };
            if let Some((kind, reason)) = problem {
                summary.broken_attachments += 1;
                issues.push(issue(
                    kind,
                    Some(&loaded.rel),
                    id,
                    format!(
                        "attachment reference `{}` on line {}: {reason}",
                        attachment.target_path,
                        attachment.line + 1
                    ),
                ));
            }
        }
    }
    for (id, notes) in &by_id {
        if notes.len() > 1 {
            summary.duplicate_ids += 1;
            let paths: Vec<&str> = notes.iter().map(|note| note.rel.as_str()).collect();
            issues.push(issue(
                "duplicate_id",
                None,
                Some(id),
                format!(
                    "id {id} is used by {} notes: {}",
                    notes.len(),
                    paths.join(", ")
                ),
            ));
        }
    }

    // External superseded_by pointers can dangle or form cycles; note writes
    // prevent these, doctor reports them without rewriting Markdown.
    let mut superseded_next: HashMap<String, String> = HashMap::new();
    for (id, notes) in &by_id {
        if notes.len() != 1 {
            continue;
        }
        // Only consider the canonical unique-id notes for chain checks.
        let note = &notes[0];
        if let Some(target) = note
            .parsed
            .note
            .as_ref()
            .and_then(|meta| meta.metadata.superseded_by.clone())
        {
            if target == *id {
                summary.invalid_superseded_by += 1;
                issues.push(issue(
                    "invalid_superseded_by",
                    Some(&note.rel),
                    Some(id),
                    format!("superseded_by points to itself: {id}"),
                ));
                continue;
            }
            if !by_id.contains_key(&target) {
                summary.invalid_superseded_by += 1;
                issues.push(issue(
                    "dangling_superseded_by",
                    Some(&note.rel),
                    Some(id),
                    format!("superseded_by target does not exist: {target}"),
                ));
                continue;
            }
            superseded_next.insert(id.clone(), target);
        }
    }
    let mut reported_cycles: BTreeSet<Vec<String>> = BTreeSet::new();
    for start in superseded_next.keys() {
        let mut order: Vec<String> = Vec::new();
        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut current = start.clone();
        while let Some(next) = superseded_next.get(&current) {
            if let Some(index) = seen.get(&current) {
                let mut cycle: Vec<String> = order[*index..].to_vec();
                let min_pos = cycle
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, node)| node.as_str())
                    .map(|(idx, _)| idx)
                    .unwrap_or(0);
                cycle.rotate_left(min_pos);
                if reported_cycles.insert(cycle.clone()) {
                    summary.invalid_superseded_by += 1;
                    let first_path = by_id
                        .get(&cycle[0])
                        .and_then(|notes| notes.first())
                        .map(|note| note.rel.clone());
                    let mut text = cycle.join(" -> ");
                    text.push_str(" -> ");
                    text.push_str(&cycle[0]);
                    issues.push(issue(
                        "superseded_cycle",
                        first_path.as_deref(),
                        cycle.first().map(String::as_str),
                        format!("superseded_by cycle: {text}"),
                    ));
                }
                break;
            }
            seen.insert(current.clone(), order.len());
            order.push(current.clone());
            current = next.clone();
        }
    }

    let active_leases = all_active_summaries(&note.vault_root, now)?;
    let managed_ids: HashSet<String> = by_id.keys().cloned().collect();
    for lease in &active_leases {
        if !managed_ids.contains(&lease.id) {
            issues.push(issue(
                "orphan_lease",
                None,
                Some(&lease.id),
                format!(
                    "active lease for id {} does not match any managed note (expires {})",
                    lease.id,
                    crate::clock::format_utc(lease.expires_at)
                ),
            ));
        }
    }
    summary.active_leases = active_leases.len();
    summary.issues = issues.len();
    expired_paths.sort();
    review_due_paths.sort();
    unverified_paths.sort();
    inactive_paths.sort();
    untrusted_paths.sort();
    trust_invalidated_paths.sort();
    Ok(DoctorReport {
        today,
        vault: note.vault_root.to_string_lossy().into_owned(),
        strict_hash,
        cache,
        summary,
        issues,
        unverified_paths,
        review_due_paths,
        expired_paths,
        inactive_paths,
        untrusted_paths,
        trust_invalidated_paths,
        active_leases,
    })
}
