use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Standard,
    Wikilink,
    BlockRef,
    Embed,
}

impl LinkKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Wikilink => "wikilink",
            Self::BlockRef => "block_ref",
            Self::Embed => "embed",
        }
    }
}

/// A link occurrence found in a Markdown body. Byte spans index into that body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawLink {
    pub kind: LinkKind,
    /// Exact source text of the complete link (or embed).
    pub raw: String,
    /// Raw target part as written (including `#anchor` / `|alias` for wiki).
    pub raw_target: String,
    /// Note component: relative path for standard links, note name for wiki.
    pub target_note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    pub span_start: usize,
    pub span_end: usize,
    /// Byte range to replace when the target path changes.
    pub target_span_start: usize,
    pub target_span_end: usize,
    /// Trimmed source line containing the link (for backlink context).
    pub context: String,
    /// Line number (0-based) of the link in the body.
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockInfo {
    pub block_id: String,
    pub line: usize,
    pub context: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeadingInfo {
    pub level: u8,
    pub text: String,
    pub slug: String,
    pub line: usize,
}

/// Persisted parsed view of one Markdown file; derived and rebuildable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceDoc {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub blocks: Vec<BlockInfo>,
    #[serde(default)]
    pub headings: Vec<HeadingInfo>,
    #[serde(default)]
    pub links: Vec<RawLink>,
    #[serde(default)]
    pub unmanaged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphNode {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub title: String,
    pub unmanaged: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticKind {
    DuplicateBlockId,
    MissingTarget,
    AmbiguousLink,
    MissingBlock,
    AmbiguousBlock,
    MissingHeading,
    AmbiguousHeading,
    EmbedCycle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkDiagnostic {
    pub kind: DiagnosticKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedLink {
    pub source_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    pub source_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_block_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_heading: Option<String>,
    pub kind: LinkKind,
    pub raw: String,
    pub raw_target: String,
    pub target_note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    #[serde(default)]
    pub resolved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_block: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_heading: Option<String>,
    #[serde(default)]
    pub ambiguous: bool,
    #[serde(default)]
    pub missing_target: bool,
    #[serde(default)]
    pub missing_block: bool,
    #[serde(default)]
    pub missing_heading: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<String>,
    pub context: String,
    pub span_start: usize,
    pub span_end: usize,
    pub target_span_start: usize,
    pub target_span_end: usize,
}

impl ResolvedLink {
    pub fn status_label(&self) -> &'static str {
        if self.resolved {
            "resolved"
        } else if self.ambiguous {
            "ambiguous"
        } else if self.missing_block {
            "missing_block"
        } else if self.missing_heading {
            "missing_heading"
        } else {
            "missing"
        }
    }
}

/// Complete derived link view for a vault snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkGraph {
    #[serde(default)]
    pub nodes: Vec<GraphNode>,
    /// Every parsed link, including unresolved ones, in deterministic order.
    #[serde(default)]
    pub links: Vec<ResolvedLink>,
    #[serde(default)]
    pub diagnostics: Vec<LinkDiagnostic>,
}

impl LinkGraph {
    pub fn node_by_path(&self, path: &str) -> Option<&GraphNode> {
        self.nodes.iter().find(|node| node.path == path)
    }

    pub fn node_by_id(&self, id: &str) -> Vec<&GraphNode> {
        self.nodes
            .iter()
            .filter(|node| node.id.as_deref() == Some(id))
            .collect()
    }

    /// Resolved edges only, suitable for the graph view.
    pub fn edges(&self) -> impl Iterator<Item = &ResolvedLink> {
        self.links.iter().filter(|link| link.resolved)
    }

    /// Backlinks to a note path, optionally filtered to one target block.
    /// When `include_block_targets` is false, links whose explicit target is a
    /// block are still included for the note's backlink panel.
    pub fn backlinks(&self, target_path: &str, target_block: Option<&str>) -> Vec<&ResolvedLink> {
        self.links
            .iter()
            .filter(|link| {
                link.resolved
                    && link.target_path.as_deref() == Some(target_path)
                    && match target_block {
                        Some(block) => link.target_block.as_deref() == Some(block),
                        None => true,
                    }
            })
            .collect()
    }

    pub fn outbound(&self, source_path: &str) -> Vec<&ResolvedLink> {
        self.links
            .iter()
            .filter(|link| link.source_path == source_path)
            .collect()
    }
}

/// One contiguous canonical source mapping, used when scanning notes.
pub fn build_source_doc(
    path: &str,
    id: Option<String>,
    title: &str,
    aliases: &[String],
    body: &str,
    unmanaged: bool,
) -> SourceDoc {
    let blocks = extract_blocks(body);
    let headings = extract_headings(body);
    let mut links = extract_links(body);
    let block_by_line: HashMap<usize, &BlockInfo> =
        blocks.iter().map(|block| (block.line, block)).collect();
    let mut heading_by_line: BTreeMap<usize, &HeadingInfo> = BTreeMap::new();
    for heading in &headings {
        heading_by_line.insert(heading.line, heading);
    }
    for link in &mut links {
        if let Some(block) = block_by_line.get(&link.line) {
            link.context = if block.context.is_empty() {
                link.context.clone()
            } else {
                block.context.clone()
            };
        }
    }
    SourceDoc {
        path: path.to_string(),
        id,
        title: title.to_string(),
        aliases: aliases.to_vec(),
        blocks,
        headings,
        links,
        unmanaged,
    }
}

fn line_ranges(body: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let bytes = body.as_bytes();
    let mut start = 0usize;
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' {
            let end = if index > start && bytes[index - 1] == b'\r' {
                index - 1
            } else {
                index
            };
            ranges.push((start, end));
            start = index + 1;
        }
    }
    if start <= body.len() {
        ranges.push((start, body.len()));
    }
    ranges
}

pub fn extract_blocks(body: &str) -> Vec<BlockInfo> {
    let mut blocks = Vec::new();
    let mut in_fence = false;
    let mut previous_nonempty = String::new();
    for (line_no, (start, end)) in line_ranges(body).into_iter().enumerate() {
        let line = body[start..end].trim_end();
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if let Some((before, block_id)) = split_trailing_block_id(line) {
            let context = if before.trim().is_empty() {
                previous_nonempty.clone()
            } else {
                before.trim().to_string()
            };
            blocks.push(BlockInfo {
                block_id: block_id.to_string(),
                line: line_no,
                context: truncate_chars(&context, 240),
            });
            if !before.trim().is_empty() {
                previous_nonempty = before.trim().to_string();
            }
            continue;
        }
        if !line.trim().is_empty() {
            previous_nonempty = line.trim().to_string();
        }
    }
    blocks
}

fn split_trailing_block_id(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim_end();
    let marker_start = trimmed.rfind('^')?;
    let candidate = &trimmed[marker_start + 1..];
    if candidate.is_empty()
        || candidate.len() > 64
        || !candidate
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    {
        return None;
    }
    if marker_start > 0 {
        let previous = trimmed[..marker_start].chars().next_back()?;
        if !previous.is_whitespace() {
            return None;
        }
    }
    Some((&trimmed[..marker_start], candidate))
}

pub fn extract_headings(body: &str) -> Vec<HeadingInfo> {
    let mut headings = Vec::new();
    let mut in_fence = false;
    for (line_no, (start, end)) in line_ranges(body).into_iter().enumerate() {
        let line = body[start..end].trim_end();
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
        if hashes == 0 || hashes > 6 {
            continue;
        }
        let rest = &trimmed[hashes..];
        if !rest.starts_with(' ') && !rest.starts_with('\t') {
            continue;
        }
        let text = rest.trim().trim_end_matches('#').trim();
        if text.is_empty() {
            continue;
        }
        headings.push(HeadingInfo {
            level: hashes as u8,
            text: text.to_string(),
            slug: heading_slug(text),
            line: line_no,
        });
    }
    headings
}

pub fn heading_slug(text: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in text.trim().chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() || ch == '_' {
            slug.push(ch);
            last_dash = false;
        } else if (ch == '-' || ch.is_whitespace()) && !slug.is_empty() && !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    slug.trim_matches('-').to_string()
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// Mark bytes that are inside fenced code blocks or inline code spans so links
/// in code examples are not mistaken for graph edges.
fn excluded_ranges(body: &str) -> Vec<bool> {
    let bytes = body.as_bytes();
    let mut excluded = vec![false; bytes.len()];
    let mut in_fence = false;
    let mut fence_char = 0u8;
    let mut fence_len = 0usize;
    for (start, end) in line_ranges(body) {
        let line = &body[start..end];
        let trimmed = line.trim_start();
        let leading_spaces = line.len() - trimmed.len();
        let marker = trimmed.as_bytes().first().copied();
        if !in_fence {
            if matches!(marker, Some(b'`') | Some(b'~')) {
                let ch = marker.unwrap();
                let run = trimmed.bytes().take_while(|b| *b == ch).count();
                if run >= 3 {
                    in_fence = true;
                    fence_char = ch;
                    fence_len = run;
                    for flag in &mut excluded[start..end] {
                        *flag = true;
                    }
                    continue;
                }
            }
        } else {
            for flag in &mut excluded[start..end] {
                *flag = true;
            }
            if marker == Some(fence_char) {
                let run = trimmed.bytes().take_while(|b| *b == fence_char).count();
                if run >= fence_len {
                    in_fence = false;
                }
            }
            continue;
        }
        let _ = leading_spaces;
    }
    // Inline code spans outside fenced blocks.
    let mut i = 0usize;
    while i < bytes.len() {
        if excluded[i] || bytes[i] != b'`' {
            i += 1;
            continue;
        }
        let mut run = 0usize;
        while i + run < bytes.len() && bytes[i + run] == b'`' && !excluded[i + run] {
            run += 1;
        }
        if run == 0 {
            i += 1;
            continue;
        }
        let mut j = i + run;
        let mut found = None;
        while j < bytes.len() {
            if excluded[j] {
                break;
            }
            if bytes[j] == b'`' {
                let mut close_run = 0usize;
                while j + close_run < bytes.len() && bytes[j + close_run] == b'`' {
                    close_run += 1;
                }
                if close_run == run {
                    found = Some(j + close_run);
                    break;
                }
                j += close_run;
                continue;
            }
            j += 1;
        }
        if let Some(end) = found {
            for flag in &mut excluded[i..end] {
                *flag = true;
            }
            i = end;
        } else {
            i += run;
        }
    }
    excluded
}

pub fn extract_links(body: &str) -> Vec<RawLink> {
    let excluded = excluded_ranges(body);
    let mut links = Vec::new();
    let bytes = body.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if excluded[i] || !body.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let escaped = i > 0 && bytes[i - 1] == b'\\' && !excluded[i - 1];
        // Wikilink / embed prefix.
        if !escaped {
            let (prefix_len, embed) = if body[i..].starts_with("![[") {
                (3usize, true)
            } else if body[i..].starts_with("[[") {
                (2usize, false)
            } else {
                (0usize, false)
            };
            if prefix_len > 0
                && let Some(close_rel) = body[i + prefix_len..].find("]]")
            {
                let close = i + prefix_len + close_rel;
                if !body[i..close].contains('\n') {
                    let inner_start = i + prefix_len;
                    let inner = &body[inner_start..close];
                    if let Some(link) =
                        parse_wikilink(body, i, close + 2, inner_start, inner, embed)
                    {
                        links.push(link);
                        i = close + 2;
                        continue;
                    }
                }
            }
        }
        // Standard inline Markdown link (not an image).
        if bytes[i] == b'['
            && !escaped
            && !(i > 0 && bytes[i - 1] == b'!')
            && let Some(link) = parse_standard_link(body, &excluded, i)
        {
            let end = link.span_end;
            links.push(link);
            i = end.max(i + 1);
            continue;
        }
        i += 1;
    }
    links
}

fn parse_wikilink(
    body: &str,
    span_start: usize,
    span_end: usize,
    inner_start: usize,
    inner: &str,
    embed: bool,
) -> Option<RawLink> {
    let alias_sep = inner.find('|');
    let (target_part, alias) = match alias_sep {
        Some(pos) => (&inner[..pos], Some(inner[pos + 1..].to_string())),
        None => (inner, None),
    };
    let anchor_rel = target_part.find('#');
    let (note_raw, anchor) = match anchor_rel {
        Some(pos) => (
            &target_part[..pos],
            Some(target_part[pos + 1..].to_string()),
        ),
        None => (target_part, None),
    };
    let note_trimmed = note_raw.trim();
    if note_trimmed.is_empty() {
        return None;
    }
    let leading_ws = note_raw.len() - note_raw.trim_start().len();
    let target_span_start = inner_start + leading_ws;
    let target_span_end = target_span_start + note_trimmed.len();
    let kind = if embed {
        LinkKind::Embed
    } else if anchor.as_deref().is_some_and(|a| a.starts_with('^')) {
        LinkKind::BlockRef
    } else {
        LinkKind::Wikilink
    };
    let line = body[..span_start].bytes().filter(|b| *b == b'\n').count();
    let context = line_context(body, span_start);
    Some(RawLink {
        kind,
        raw: body[span_start..span_end].to_string(),
        raw_target: inner.to_string(),
        target_note: note_trimmed.to_string(),
        anchor,
        alias,
        span_start,
        span_end,
        target_span_start,
        target_span_end,
        context,
        line,
    })
}

fn find_matching_bracket(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    let mut in_code = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            return None;
        }
        if b == b'`' {
            in_code = !in_code;
        } else if !in_code {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'[' {
                depth += 1;
            } else if b == b']' {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
        }
        i += 1;
    }
    None
}

struct InlineDest<'a> {
    raw_target: &'a str,
    decoded_path: String,
    anchor: Option<String>,
    span_end: usize,
    dest_start: usize,
    dest_end: usize,
}

fn parse_inline_destination<'a>(
    body: &'a str,
    excluded: &[bool],
    open: usize,
) -> Option<InlineDest<'a>> {
    let bytes = body.as_bytes();
    let close_bracket = find_matching_bracket(bytes, open)?;
    if close_bracket + 1 >= bytes.len() || bytes[close_bracket + 1] != b'(' {
        return None;
    }
    let mut cursor = close_bracket + 2;
    while cursor < bytes.len() && matches!(bytes[cursor], b' ' | b'\t') {
        cursor += 1;
    }
    if cursor >= bytes.len() || bytes[cursor] == b'\n' {
        return None;
    }
    let dest_start = cursor;
    let angle = bytes[cursor] == b'<';
    let (dest_inner_start, dest_end, range_end) = if angle {
        let inner_start = cursor + 1;
        let relative = body[inner_start..].find('>')?;
        let end = inner_start + relative;
        (inner_start, end, end + 1)
    } else {
        let mut i = cursor;
        let mut depth = 0usize;
        while i < bytes.len() {
            let b = bytes[i];
            if b == b'\n' {
                return None;
            }
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'(' {
                depth += 1;
            } else if b == b')' {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            } else if b.is_ascii_whitespace() && depth == 0 {
                break;
            }
            i += 1;
        }
        (cursor, i, i)
    };
    let dest = &body[dest_inner_start..dest_end];
    // Skip optional whitespace/title, require the closing parenthesis.
    let mut after = range_end;
    while after < bytes.len() && matches!(bytes[after], b' ' | b'\t') {
        after += 1;
    }
    if after < bytes.len() && !matches!(bytes[after], b')') && !matches!(bytes[after], b'"' | b'\'')
    {
        return None;
    }
    let mut scan = after;
    let mut quote: Option<u8> = None;
    while scan < bytes.len() {
        let b = bytes[scan];
        if b == b'\n' {
            return None;
        }
        if let Some(q) = quote {
            if b == b'\\' {
                scan += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b')' {
            break;
        }
        scan += 1;
    }
    if scan >= bytes.len() || bytes[scan] != b')' {
        return None;
    }
    let span_end = scan + 1;
    if excluded[open..span_end.min(excluded.len())]
        .iter()
        .any(|flag| *flag)
    {
        return None;
    }
    let dest_unescaped = dest.replace("\\(", "(").replace("\\)", ")");
    let (path_part, anchor) = match dest_unescaped.split_once('#') {
        Some((path, anchor)) => (path, Some(anchor.to_string())),
        None => (dest_unescaped.as_str(), None),
    };
    if path_part.is_empty() {
        return None;
    }
    let decoded_path = percent_decode(path_part);
    let target_span_start = dest_start;
    let target_span_end = if angle { range_end } else { dest_end };
    Some(InlineDest {
        raw_target: dest,
        decoded_path,
        anchor: anchor.map(|a| percent_decode(&a)),
        span_end,
        dest_start: target_span_start,
        dest_end: target_span_end,
    })
}

fn has_uri_scheme(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if matches!(
        lower.split(':').next(),
        Some("http" | "https" | "mailto" | "data" | "ftp" | "file" | "javascript" | "obsidian")
    ) && lower.contains(':')
    {
        return true;
    }
    // Any other RFC-style scheme is also not a local relative attachment.
    if let Some(colon) = lower.find(':') {
        let scheme = &lower[..colon];
        return !scheme.is_empty()
            && scheme
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'));
    }
    false
}

fn parse_standard_link(body: &str, excluded: &[bool], open: usize) -> Option<RawLink> {
    let parsed = parse_inline_destination(body, excluded, open)?;
    let lower = parsed.decoded_path.to_ascii_lowercase();
    if !lower.ends_with(".md") || has_uri_scheme(&parsed.decoded_path) {
        return None;
    }
    let line = body[..open].bytes().filter(|b| *b == b'\n').count();
    let context = line_context(body, open);
    Some(RawLink {
        kind: LinkKind::Standard,
        raw: body[open..parsed.span_end].to_string(),
        raw_target: parsed.raw_target.to_string(),
        target_note: parsed.decoded_path,
        anchor: parsed.anchor,
        alias: None,
        span_start: open,
        span_end: parsed.span_end,
        target_span_start: parsed.dest_start,
        target_span_end: parsed.dest_end,
        context,
        line,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentRef {
    pub raw_target: String,
    pub target_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_path: Option<String>,
    pub escapes_vault: bool,
    pub line: usize,
}

/// Extract relative Markdown link/image targets that point at non-note files
/// (attachments). These are not graph edges, but doctor checks that they still
/// resolve after note moves and external renames.
pub fn extract_attachment_refs(source_path: &str, body: &str) -> Vec<AttachmentRef> {
    let excluded = excluded_ranges(body);
    let bytes = body.as_bytes();
    let mut refs = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if excluded[i] || !body.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let escaped = i > 0 && bytes[i - 1] == b'\\' && !excluded[i - 1];
        if !escaped
            && bytes[i] == b'['
            && let Some(parsed) = parse_inline_destination(body, &excluded, i)
        {
            let lower = parsed.decoded_path.to_ascii_lowercase();
            let path = parsed.decoded_path.trim();
            if !lower.ends_with(".md")
                && !path.is_empty()
                && !path.starts_with('/')
                && !path.starts_with('\\')
                && !has_uri_scheme(path)
            {
                let resolved = normalize_relative(source_path, path);
                let escapes_vault = resolved.is_none();
                refs.push(AttachmentRef {
                    raw_target: parsed.raw_target.to_string(),
                    target_path: path.to_string(),
                    anchor: parsed.anchor,
                    resolved_path: resolved,
                    escapes_vault,
                    line: body[..i].bytes().filter(|b| *b == b'\n').count(),
                });
            }
            i = parsed.span_end.max(i + 1);
            continue;
        }
        i += 1;
    }
    refs
}

fn line_context(body: &str, offset: usize) -> String {
    let line_start = body[..offset].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = body[offset..]
        .find('\n')
        .map(|i| offset + i)
        .unwrap_or(body.len());
    truncate_chars(body[line_start..line_end].trim(), 240)
}

pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (hi, lo) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

fn normalize_relative(source_path: &str, target: &str) -> Option<String> {
    let target = target.replace('\\', "/");
    if target.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    if let Some(index) = source_path.rfind('/') {
        parts.extend(source_path[..index].split('/').filter(|p| !p.is_empty()));
    }
    for component in target.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn resolve_standard_target<'a>(
    sources_by_path: &HashMap<&str, &'a SourceDoc>,
    source_path: &str,
    target_note: &str,
) -> Option<(&'a SourceDoc, String)> {
    let normalized = normalize_relative(source_path, target_note)?;
    sources_by_path
        .get(normalized.as_str())
        .map(|doc| (*doc, normalized))
}

/// Precomputed case-folded lookup tables for wiki-style links. A large vault
/// can contain thousands of links; scanning every note for each link makes
/// graph construction quadratic, while this keeps each lookup proportional to
/// the number of candidates sharing a stem/title/alias.
struct WikiLookup {
    by_stem_lower: HashMap<String, Vec<usize>>,
    by_title_lower: HashMap<String, Vec<usize>>,
    by_alias_lower: HashMap<String, Vec<usize>>,
    path_without_ext_lower: Vec<String>,
}

impl WikiLookup {
    fn new(sources: &[&SourceDoc]) -> Self {
        let mut by_stem_lower: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_title_lower: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_alias_lower: HashMap<String, Vec<usize>> = HashMap::new();
        let mut path_without_ext_lower = Vec::with_capacity(sources.len());
        for (index, doc) in sources.iter().enumerate() {
            let file_name = doc.path.rsplit('/').next().unwrap_or(&doc.path);
            let stem = file_name.strip_suffix(".md").unwrap_or(file_name);
            by_stem_lower
                .entry(stem.to_lowercase())
                .or_default()
                .push(index);
            by_title_lower
                .entry(doc.title.trim().to_lowercase())
                .or_default()
                .push(index);
            for alias in &doc.aliases {
                by_alias_lower
                    .entry(alias.trim().to_lowercase())
                    .or_default()
                    .push(index);
            }
            let path_without_ext = doc.path.strip_suffix(".md").unwrap_or(&doc.path);
            path_without_ext_lower.push(path_without_ext.to_lowercase());
        }
        Self {
            by_stem_lower,
            by_title_lower,
            by_alias_lower,
            path_without_ext_lower,
        }
    }
}

fn wiki_matches<'a>(
    sources: &[&'a SourceDoc],
    lookup: &WikiLookup,
    target: &str,
) -> Vec<&'a SourceDoc> {
    let normalized_target = target.trim().trim_end_matches(".md").replace('\\', "/");
    let lower_target = normalized_target.to_lowercase();
    let has_slash = normalized_target.contains('/');
    let mut matched: BTreeSet<usize> = BTreeSet::new();
    if has_slash {
        let Some(last_segment) = normalized_target.rsplit('/').next() else {
            return Vec::new();
        };
        if let Some(candidates) = lookup.by_stem_lower.get(&last_segment.to_lowercase()) {
            let suffix = format!("/{lower_target}");
            for &index in candidates {
                let doc = sources[index];
                let path_without_ext = doc.path.strip_suffix(".md").unwrap_or(&doc.path);
                let name_match = path_without_ext.eq_ignore_ascii_case(&normalized_target)
                    || lookup.path_without_ext_lower[index].ends_with(&suffix);
                if name_match {
                    matched.insert(index);
                }
            }
        }
    } else if let Some(candidates) = lookup.by_stem_lower.get(&lower_target) {
        // Bucket membership is exactly the no-slash name_match condition.
        matched.extend(candidates.iter().copied());
    }
    if let Some(candidates) = lookup.by_title_lower.get(&lower_target) {
        matched.extend(candidates.iter().copied());
    }
    if let Some(candidates) = lookup.by_alias_lower.get(&lower_target) {
        matched.extend(candidates.iter().copied());
    }
    matched.into_iter().map(|index| sources[index]).collect()
}

fn resolve_heading(doc: &SourceDoc, anchor: &str) -> std::result::Result<HeadingInfo, bool> {
    let trimmed = anchor.trim().trim_start_matches('#');
    let lowered = trimmed.to_lowercase();
    let slug = heading_slug(trimmed);
    let mut found: Vec<HeadingInfo> = Vec::new();
    for heading in &doc.headings {
        if heading.text.trim().to_lowercase() == lowered
            || heading.slug == slug
            || heading.slug == lowered
        {
            found.push(heading.clone());
        }
    }
    match found.len() {
        0 => Err(false),
        1 => Ok(found.remove(0)),
        _ => Err(true),
    }
}

/// Build the complete derived graph and diagnostics from parsed source docs.
pub fn build_link_graph(sources: &[SourceDoc]) -> LinkGraph {
    build_link_graph_refs(sources.iter())
}

/// Borrowing variant for callers that already keep source docs in a map or
/// collection and would otherwise clone every document just to build a graph.
pub fn build_link_graph_refs<'a>(sources: impl IntoIterator<Item = &'a SourceDoc>) -> LinkGraph {
    let mut sorted: Vec<&SourceDoc> = sources.into_iter().collect();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    let mut sources_by_path: HashMap<&str, &SourceDoc> = HashMap::new();
    for doc in &sorted {
        sources_by_path.insert(doc.path.as_str(), *doc);
    }
    let wiki_lookup = WikiLookup::new(&sorted);
    let nodes: Vec<GraphNode> = sorted
        .iter()
        .map(|doc| GraphNode {
            path: doc.path.clone(),
            id: doc.id.clone(),
            title: doc.title.clone(),
            unmanaged: doc.unmanaged,
        })
        .collect();
    let mut diagnostics = Vec::new();
    // Duplicate block IDs inside one note.
    for doc in &sorted {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for block in &doc.blocks {
            *seen.entry(block.block_id.as_str()).or_insert(0) += 1;
        }
        for (block_id, count) in seen {
            if count > 1 {
                diagnostics.push(LinkDiagnostic {
                    kind: DiagnosticKind::DuplicateBlockId,
                    source_path: Some(doc.path.clone()),
                    target: Some(format!("^{block_id}")),
                    message: format!(
                        "{} contains duplicate block ID ^{block_id} ({count} occurrences)",
                        doc.path
                    ),
                    raw: None,
                });
            }
        }
    }
    let mut resolved_links = Vec::new();
    for doc in &sorted {
        let mut heading_at_line = BTreeMap::new();
        for heading in &doc.headings {
            heading_at_line.insert(heading.line, heading.text.clone());
        }
        for raw in &doc.links {
            let latest_heading = doc
                .headings
                .iter()
                .filter(|heading| heading.line <= raw.line)
                .max_by_key(|heading| heading.line)
                .map(|heading| heading.text.clone());
            let source_block_id = doc
                .blocks
                .iter()
                .find(|block| block.line == raw.line)
                .map(|block| block.block_id.clone());
            let mut resolved = ResolvedLink {
                source_path: doc.path.clone(),
                source_id: doc.id.clone(),
                source_title: doc.title.clone(),
                source_block_id,
                source_heading: latest_heading,
                kind: raw.kind,
                raw: raw.raw.clone(),
                raw_target: raw.raw_target.clone(),
                target_note: raw.target_note.clone(),
                anchor: raw.anchor.clone(),
                resolved: false,
                target_path: None,
                target_block: None,
                target_heading: None,
                ambiguous: false,
                missing_target: false,
                missing_block: false,
                missing_heading: false,
                candidates: Vec::new(),
                context: raw.context.clone(),
                span_start: raw.span_start,
                span_end: raw.span_end,
                target_span_start: raw.target_span_start,
                target_span_end: raw.target_span_end,
            };
            let target_doc: Option<&SourceDoc>;
            match raw.kind {
                LinkKind::Standard => {
                    if let Some((found, normalized)) =
                        resolve_standard_target(&sources_by_path, &doc.path, &raw.target_note)
                    {
                        target_doc = Some(found);
                        resolved.target_path = Some(normalized);
                    } else {
                        target_doc = None;
                        resolved.missing_target = true;
                    }
                }
                LinkKind::Wikilink | LinkKind::BlockRef | LinkKind::Embed => {
                    let matches = wiki_matches(&sorted, &wiki_lookup, &raw.target_note);
                    if matches.len() == 1 {
                        target_doc = Some(matches[0]);
                        resolved.target_path = Some(matches[0].path.clone());
                    } else if matches.len() > 1 {
                        target_doc = None;
                        resolved.ambiguous = true;
                        resolved.candidates = matches
                            .iter()
                            .map(|doc| doc.path.clone())
                            .collect::<BTreeSet<_>>()
                            .into_iter()
                            .collect();
                    } else {
                        target_doc = None;
                        resolved.missing_target = true;
                    }
                }
            }
            if let Some(target) = target_doc {
                match raw
                    .anchor
                    .as_deref()
                    .map(str::trim)
                    .filter(|a| !a.is_empty())
                {
                    Some(anchor) if anchor.starts_with('^') => {
                        let block_id = &anchor[1..];
                        let matches: Vec<&BlockInfo> = target
                            .blocks
                            .iter()
                            .filter(|block| block.block_id == block_id)
                            .collect();
                        if matches.len() == 1 {
                            resolved.target_block = Some(block_id.to_string());
                            resolved.resolved = true;
                        } else if matches.len() > 1 {
                            resolved.ambiguous = true;
                            resolved.missing_block = true;
                            resolved.candidates = vec![target.path.clone()];
                        } else {
                            resolved.missing_block = true;
                        }
                    }
                    Some(anchor) => match resolve_heading(target, anchor) {
                        Ok(heading) => {
                            resolved.target_heading = Some(heading.text);
                            resolved.resolved = true;
                        }
                        Err(true) => {
                            resolved.ambiguous = true;
                            resolved.missing_heading = true;
                        }
                        Err(false) => {
                            resolved.missing_heading = true;
                        }
                    },
                    None => {
                        resolved.resolved = true;
                    }
                }
            }
            if !resolved.resolved {
                let kind = if resolved.missing_target {
                    DiagnosticKind::MissingTarget
                } else if resolved.missing_block {
                    if resolved.ambiguous {
                        DiagnosticKind::AmbiguousBlock
                    } else {
                        DiagnosticKind::MissingBlock
                    }
                } else if resolved.missing_heading {
                    if resolved.ambiguous {
                        DiagnosticKind::AmbiguousHeading
                    } else {
                        DiagnosticKind::MissingHeading
                    }
                } else if resolved.ambiguous {
                    DiagnosticKind::AmbiguousLink
                } else {
                    DiagnosticKind::MissingTarget
                };
                let message = if resolved.missing_target {
                    format!(
                        "{}: link target `{}` was not found",
                        doc.path, raw.target_note
                    )
                } else if resolved.missing_block {
                    format!(
                        "{}: block `{}` was not found or is ambiguous in `{}`",
                        doc.path,
                        raw.anchor.clone().unwrap_or_default(),
                        resolved.target_path.as_deref().unwrap_or("")
                    )
                } else if resolved.missing_heading {
                    format!(
                        "{}: heading `{}` was not found or is ambiguous in `{}`",
                        doc.path,
                        raw.anchor.clone().unwrap_or_default(),
                        resolved.target_path.as_deref().unwrap_or("")
                    )
                } else {
                    format!(
                        "{}: link target `{}` is ambiguous ({})",
                        doc.path,
                        raw.target_note,
                        resolved.candidates.join(", ")
                    )
                };
                diagnostics.push(LinkDiagnostic {
                    kind,
                    source_path: Some(doc.path.clone()),
                    target: resolved
                        .target_path
                        .clone()
                        .or_else(|| Some(raw.target_note.clone())),
                    message,
                    raw: Some(raw.raw.clone()),
                });
            }
            resolved_links.push(resolved);
        }
    }
    let mut graph = LinkGraph {
        nodes,
        links: resolved_links,
        diagnostics,
    };
    detect_embed_cycles(&mut graph);
    graph
}

fn detect_embed_cycles(graph: &mut LinkGraph) {
    let mut adjacency: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for link in &graph.links {
        if link.kind == LinkKind::Embed
            && link.resolved
            && let Some(target) = link.target_path.as_deref()
        {
            adjacency
                .entry(link.source_path.as_str())
                .or_default()
                .push(target);
        }
    }
    let nodes: Vec<String> = adjacency.keys().map(|s| (*s).to_string()).collect();
    let mut cycles: BTreeSet<Vec<String>> = BTreeSet::new();
    for start in &nodes {
        let mut stack = vec![start.clone()];
        let mut path = vec![start.clone()];
        let mut on_path: HashSet<String> = HashSet::new();
        on_path.insert(start.clone());
        dfs_cycles(
            start,
            &adjacency,
            &mut stack,
            &mut path,
            &mut on_path,
            &mut cycles,
        );
    }
    for cycle in cycles {
        let mut message = cycle.join(" -> ");
        if let Some(first) = cycle.first() {
            message.push_str(" -> ");
            message.push_str(first);
        }
        graph.diagnostics.push(LinkDiagnostic {
            kind: DiagnosticKind::EmbedCycle,
            source_path: cycle.first().cloned(),
            target: cycle.last().cloned(),
            message: format!("embed cycle: {message}"),
            raw: None,
        });
    }
}

fn dfs_cycles<'a>(
    current: &'a str,
    adjacency: &BTreeMap<&'a str, Vec<&'a str>>,
    stack: &mut Vec<String>,
    path: &mut Vec<String>,
    on_path: &mut HashSet<String>,
    cycles: &mut BTreeSet<Vec<String>>,
) {
    // Keep recursion bounded; a personal vault is small and embed cycles are
    // rare, but we avoid pathological exponential revisits by limiting depth.
    if path.len() > 256 {
        return;
    }
    let Some(neighbors) = adjacency.get(current) else {
        stack.pop();
        path.pop();
        return;
    };
    for next in neighbors {
        if on_path.contains(*next) {
            if let Some(pos) = path.iter().position(|node| node == next) {
                let cycle: Vec<String> = path[pos..].to_vec();
                // Canonical rotation so the same cycle is reported once.
                let min_pos = cycle
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, node)| node.as_str())
                    .map(|(idx, _)| idx)
                    .unwrap_or(0);
                let mut canonical = cycle.clone();
                canonical.rotate_left(min_pos);
                cycles.insert(canonical);
            }
            continue;
        }
        on_path.insert((*next).to_string());
        path.push((*next).to_string());
        dfs_cycles(next, adjacency, stack, path, on_path, cycles);
        path.pop();
        on_path.remove(*next);
    }
    stack.pop();
}

/// Resolve a link target against a fresh graph; useful for `doctor` and move.
pub fn resolve_wikilink_name(sources: &[SourceDoc], target: &str) -> Vec<String> {
    let refs: Vec<&SourceDoc> = sources.iter().collect();
    let lookup = WikiLookup::new(&refs);
    wiki_matches(&refs, &lookup, target)
        .into_iter()
        .map(|doc| doc.path.clone())
        .collect()
}
