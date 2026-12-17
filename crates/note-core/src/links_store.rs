use crate::error::{CoreError, Result};
use crate::links::{LinkGraph, LinkKind, ResolvedLink};
use crate::path_safety::{format_markdown_destination, relative_link_path};

/// Backlinks to a note (optionally only links targeting one block).
pub fn backlinks_for(
    graph: &LinkGraph,
    target_path: &str,
    target_block: Option<&str>,
) -> Vec<ResolvedLink> {
    graph
        .backlinks(target_path, target_block)
        .into_iter()
        .cloned()
        .collect()
}

/// Resolved outgoing links from a note, for diagnostics and future GUI views.
pub fn outgoing_for(graph: &LinkGraph, source_path: &str) -> Vec<ResolvedLink> {
    graph.outbound(source_path).into_iter().cloned().collect()
}

/// Replacement text for a Standard Markdown link's destination (including
/// any angle brackets and anchor).
pub fn standard_move_replacement(
    source_path: &str,
    new_path: &str,
    anchor: Option<&str>,
) -> String {
    let relative = relative_link_path(source_path, new_path);
    format_markdown_destination(&relative, anchor)
}

/// Replacement text for only the target-note component of a wikilink, block
/// reference or embed. Anchors and display aliases are preserved.
pub fn wikilink_move_replacement(link: &ResolvedLink, new_path: &str) -> String {
    let file_name = new_path.rsplit('/').next().unwrap_or(new_path);
    let stem = file_name.strip_suffix(".md").unwrap_or(file_name);
    if link.target_note.contains('/') {
        new_path.strip_suffix(".md").unwrap_or(new_path).to_string()
    } else if link.target_note.to_ascii_lowercase().ends_with(".md") {
        file_name.to_string()
    } else {
        stem.to_string()
    }
}

/// Apply non-overlapping byte-range replacements to a Markdown body. Ranges
/// refer to the original string.
pub fn apply_replacements(
    body: &str,
    mut replacements: Vec<(usize, usize, String)>,
) -> Result<String> {
    replacements.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut previous_start = usize::MAX;
    let mut result = body.to_string();
    for (start, end, replacement) in replacements {
        if start >= end || end > body.len() {
            return Err(CoreError::internal("invalid link replacement range"));
        }
        if end > previous_start {
            return Err(CoreError::internal("overlapping link replacement ranges"));
        }
        if !body.is_char_boundary(start) || !body.is_char_boundary(end) {
            return Err(CoreError::internal("link replacement range splits UTF-8"));
        }
        result.replace_range(start..end, &replacement);
        previous_start = start;
    }
    Ok(result)
}

/// Build the replacement list for one source note whose links point at the
/// moved note's old path. Returns replacements only for supported note links.
pub fn move_replacements_for_source(
    graph: &LinkGraph,
    source_path: &str,
    old_path: &str,
    new_path: &str,
) -> Vec<(usize, usize, String)> {
    let mut replacements = Vec::new();
    for link in &graph.links {
        if link.source_path != source_path
            || link.target_path.as_deref() != Some(old_path)
            || !matches!(
                link.kind,
                LinkKind::Standard | LinkKind::Wikilink | LinkKind::BlockRef | LinkKind::Embed
            )
        {
            continue;
        }
        let replacement = match link.kind {
            LinkKind::Standard => {
                standard_move_replacement(source_path, new_path, link.anchor.as_deref())
            }
            LinkKind::Wikilink | LinkKind::BlockRef | LinkKind::Embed => {
                wikilink_move_replacement(link, new_path)
            }
        };
        replacements.push((link.target_span_start, link.target_span_end, replacement));
    }
    replacements
}
