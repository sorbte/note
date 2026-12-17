//! Read-only embed expansion for `![[note]]`, `![[note#^block]]` and
//! `![[note#heading]]`.
//!
//! Resolution uses the derived [`note_core::links::LinkGraph`] (never writes
//! Markdown). Expansion is depth-limited and cycle-safe; embedded content is
//! only treated as display text.

use note_core::links::{LinkGraph, LinkKind};

use crate::markdown_blocks::extract_block_text;

pub const DEFAULT_MAX_EMBED_DEPTH: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbedTarget {
    pub note: String,
    pub anchor: Option<String>,
}

/// Parse the inside of an embed token `![[...]]` into note + optional anchor.
pub fn parse_embed_target(raw: &str) -> Option<EmbedTarget> {
    let trimmed = raw.trim();
    let inner = trimmed.strip_prefix("![[")?.strip_suffix("]]")?;
    let inner = inner.split('|').next().unwrap_or(inner);
    let (note, anchor) = match inner.find('#') {
        Some(pos) => (&inner[..pos], Some(inner[pos + 1..].trim().to_string())),
        None => (inner, None),
    };
    let note = note.trim();
    if note.is_empty() {
        return None;
    }
    Some(EmbedTarget {
        note: note.to_string(),
        anchor: anchor.filter(|a| !a.is_empty()),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbedStatus {
    Ok,
    MissingTarget,
    AmbiguousTarget,
    MissingBlock,
    MissingHeading,
    Cycle,
    DepthLimit,
    MissingNoteData,
}

impl EmbedStatus {
    pub fn is_error(self) -> bool {
        self != Self::Ok
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "已加载",
            Self::MissingTarget => "嵌入目标不存在",
            Self::AmbiguousTarget => "嵌入目标有歧义（多个候选）",
            Self::MissingBlock => "目标块不存在或块 ID 有歧义",
            Self::MissingHeading => "目标标题不存在或有歧义",
            Self::Cycle => "检测到嵌入环，已阻止递归展开",
            Self::DepthLimit => "超过嵌入嵌套深度上限，未继续展开",
            Self::MissingNoteData => "无法读取嵌入目标内容",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbedNode {
    pub raw: String,
    pub status: EmbedStatus,
    pub target_title: Option<String>,
    pub target_path: Option<String>,
    pub block_id: Option<String>,
    pub heading: Option<String>,
    /// Read-only content of the embedded block/heading/note (empty on error).
    pub text: String,
    /// Nested embeds inside the embedded content, expanded recursively.
    pub children: Vec<EmbedNode>,
}

impl EmbedNode {
    /// Short label shown in the embed header.
    pub fn target_label(&self) -> String {
        let base = self
            .target_title
            .clone()
            .or_else(|| self.target_path.clone())
            .unwrap_or_else(|| "未知目标".to_string());
        if let Some(block) = &self.block_id {
            format!("{base} #^{block}")
        } else if let Some(heading) = &self.heading {
            format!("{base} § {heading}")
        } else {
            base
        }
    }
}

/// Extracts the section of a heading (heading line through the next heading of
/// the same or higher level). Mirrors the core heading parsing rules.
pub fn extract_heading_section(body: &str, heading_text: &str) -> Option<String> {
    let lines: Vec<&str> = body
        .split('\n')
        .map(|line| line.trim_end_matches('\r'))
        .collect();
    let mut in_fence = false;
    let mut found: Option<(usize, u8)> = None;
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if let Some((level, text)) = atx_heading(line) {
            if let Some((start_idx, found_level)) = found {
                if level <= found_level {
                    let section = lines[start_idx..idx].join("\n");
                    return Some(section.trim_end().to_string());
                }
            } else if text == heading_text {
                found = Some((idx, level));
            }
        }
    }
    found.map(|(start, _)| lines[start..].join("\n").trim_end().to_string())
}

fn atx_heading(line: &str) -> Option<(u8, String)> {
    let trimmed = line.trim_start();
    if line.len() - trimmed.len() > 3 {
        return None;
    }
    let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let text = rest.trim().trim_end_matches('#').trim().to_string();
    Some((hashes as u8, text))
}

pub struct EmbedResolver<'a> {
    pub graph: &'a LinkGraph,
    pub load_body: &'a dyn Fn(&str) -> Option<String>,
    pub max_depth: usize,
}

impl EmbedResolver<'_> {
    pub fn new<'a>(
        graph: &'a LinkGraph,
        load_body: &'a dyn Fn(&str) -> Option<String>,
    ) -> EmbedResolver<'a> {
        EmbedResolver {
            graph,
            load_body,
            max_depth: DEFAULT_MAX_EMBED_DEPTH,
        }
    }

    pub fn expand(&self, source_path: &str, raw: &str) -> EmbedNode {
        let mut ancestors = vec![source_path.to_string()];
        self.expand_inner(source_path, raw, 0, &mut ancestors)
    }

    fn expand_inner(
        &self,
        source_path: &str,
        raw: &str,
        depth: usize,
        ancestors: &mut Vec<String>,
    ) -> EmbedNode {
        let parsed = parse_embed_target(raw);
        let mut node = EmbedNode {
            raw: raw.to_string(),
            status: EmbedStatus::MissingTarget,
            target_title: parsed.as_ref().map(|p| p.note.clone()),
            target_path: None,
            block_id: parsed
                .as_ref()
                .and_then(|p| p.anchor.as_ref())
                .filter(|a| a.starts_with('^'))
                .map(|a| a[1..].to_string()),
            heading: parsed
                .as_ref()
                .and_then(|p| p.anchor.as_ref())
                .filter(|a| !a.starts_with('^'))
                .cloned(),
            text: String::new(),
            children: Vec::new(),
        };
        let Some(link) =
            self.graph.links.iter().find(|l| {
                l.kind == LinkKind::Embed && l.source_path == source_path && l.raw == raw
            })
        else {
            return node;
        };
        node.target_path = link.target_path.clone();
        if link.missing_block {
            node.status = EmbedStatus::MissingBlock;
            return node;
        }
        if link.missing_heading {
            node.status = EmbedStatus::MissingHeading;
            return node;
        }
        if link.ambiguous {
            node.status = EmbedStatus::AmbiguousTarget;
            node.text = format!("候选：{}", link.candidates.join("、"));
            return node;
        }
        if link.missing_target {
            node.status = EmbedStatus::MissingTarget;
            return node;
        }
        let Some(target_path) = link.target_path.clone() else {
            node.status = EmbedStatus::MissingTarget;
            return node;
        };
        node.target_path = Some(target_path.clone());
        node.block_id = link.target_block.clone();
        node.heading = link.target_heading.clone();
        if let Some(target_node) = self.graph.node_by_path(&target_path) {
            node.target_title = Some(target_node.title.clone());
        }
        if ancestors.iter().any(|path| path == &target_path) {
            node.status = EmbedStatus::Cycle;
            return node;
        }
        if depth >= self.max_depth {
            node.status = EmbedStatus::DepthLimit;
            return node;
        }
        let Some(body) = (self.load_body)(&target_path) else {
            node.status = EmbedStatus::MissingNoteData;
            return node;
        };
        let extracted = if let Some(block_id) = &link.target_block {
            extract_block_text(&body, block_id)
        } else if let Some(heading) = &link.target_heading {
            extract_heading_section(&body, heading)
        } else {
            let trimmed = body.trim_end();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        };
        let Some(text) = extracted else {
            node.status = if link.target_block.is_some() {
                EmbedStatus::MissingBlock
            } else if link.target_heading.is_some() {
                EmbedStatus::MissingHeading
            } else {
                EmbedStatus::MissingNoteData
            };
            return node;
        };
        node.text = text;
        node.status = EmbedStatus::Ok;
        ancestors.push(target_path.clone());
        let child_raws: Vec<String> = self
            .graph
            .links
            .iter()
            .filter(|l| l.kind == LinkKind::Embed && l.source_path == target_path)
            .map(|l| l.raw.clone())
            .collect();
        for child_raw in child_raws {
            node.children
                .push(self.expand_inner(&target_path, &child_raw, depth + 1, ancestors));
        }
        ancestors.pop();
        node
    }
}

/// Flatten an embed tree into readable indented text (used by tests and a
/// compact preview fallback).
pub fn flatten_embed(node: &EmbedNode, indent: usize) -> String {
    let mut out = String::new();
    let pad = " ".repeat(indent);
    out.push_str(&format!(
        "{pad}[{}] {}\n",
        node.status.label(),
        node.target_label()
    ));
    if !node.text.is_empty() {
        for line in node.text.lines() {
            out.push_str(&format!("{pad}  {line}\n"));
        }
    }
    for child in &node.children {
        out.push_str(&flatten_embed(child, indent + 2));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use note_core::links::build_link_graph;

    fn graph_for(notes: &[(&str, &str, &str)]) -> LinkGraph {
        let docs: Vec<_> = notes
            .iter()
            .map(|(path, id, body)| note_core::links::SourceDoc {
                path: (*path).to_string(),
                id: Some((*id).to_string()),
                title: (*path).to_string(),
                aliases: vec![],
                blocks: note_core::links::extract_blocks(body),
                headings: note_core::links::extract_headings(body),
                links: note_core::links::extract_links(body),
                unmanaged: false,
            })
            .collect();
        build_link_graph(&docs)
    }

    fn body_lookup<'a>(
        notes: &'a [(&'static str, &'static str, &'static str)],
    ) -> impl Fn(&str) -> Option<String> + 'a {
        move |path: &str| {
            notes
                .iter()
                .find(|(p, _, _)| *p == path)
                .map(|(_, _, body)| (*body).to_string())
        }
    }

    #[test]
    fn parses_embed_targets() {
        assert_eq!(
            parse_embed_target("![[Some Note#^blk-1|别名]]"),
            Some(EmbedTarget {
                note: "Some Note".into(),
                anchor: Some("^blk-1".into())
            })
        );
        assert_eq!(
            parse_embed_target("![[Some Note#Heading]]"),
            Some(EmbedTarget {
                note: "Some Note".into(),
                anchor: Some("Heading".into())
            })
        );
        assert_eq!(parse_embed_target("![[]]"), None);
        assert_eq!(parse_embed_target("[[x]]"), None);
    }

    #[test]
    fn expands_whole_note_block_and_heading() {
        let b_body = "Intro paragraph.\n\n## Target Heading\nHeading body text.\n\n## Next\nOther.\n\nThe block text. ^blk-1\n";
        let notes = [
            (
                "a.md",
                "01AAAAAAAAAAAAAAAAAAAAAAAA",
                "Whole note A embeds:\n![[B]]\n\nBlock: ![[B#^blk-1]]\n\nHeading: ![[B#Target Heading]]\n",
            ),
            ("b.md", "01BBBBBBBBBBBBBBBBBBBBBBBB", b_body),
        ];
        let graph = graph_for(&notes);
        let lookup = body_lookup(&notes);
        let resolver = EmbedResolver::new(&graph, &lookup);

        let whole = resolver.expand("a.md", "![[B]]");
        assert_eq!(whole.status, EmbedStatus::Ok);
        assert!(whole.text.contains("The block text."));
        assert_eq!(whole.target_title.as_deref(), Some("b.md"));

        let block = resolver.expand("a.md", "![[B#^blk-1]]");
        assert_eq!(block.status, EmbedStatus::Ok);
        assert_eq!(block.text, "The block text.");
        assert_eq!(block.block_id.as_deref(), Some("blk-1"));

        let heading = resolver.expand("a.md", "![[B#Target Heading]]");
        assert_eq!(heading.status, EmbedStatus::Ok);
        assert_eq!(heading.text, "## Target Heading\nHeading body text.");
        assert_eq!(heading.heading.as_deref(), Some("Target Heading"));
    }

    #[test]
    fn missing_and_ambiguous_targets_are_reported() {
        let notes = [
            (
                "a.md",
                "01AAAAAAAAAAAAAAAAAAAAAAAA",
                "![[Missing Note]]\n\n![[Dup]]\n\n![[B#^nope]]\n\n![[B#No Such Heading]]\n",
            ),
            ("b.md", "01BBBBBBBBBBBBBBBBBBBBBBBB", "B body\n"),
            ("x/dup.md", "01CCCCCCCCCCCCCCCCCCCCCCCC", "Dup one\n"),
            ("y/dup.md", "01DDDDDDDDDDDDDDDDDDDDDDDD", "Dup two\n"),
        ];
        let graph = graph_for(&notes);
        let lookup = body_lookup(&notes);
        let resolver = EmbedResolver::new(&graph, &lookup);
        assert_eq!(
            resolver.expand("a.md", "![[Missing Note]]").status,
            EmbedStatus::MissingTarget
        );
        let dup = resolver.expand("a.md", "![[Dup]]");
        assert_eq!(dup.status, EmbedStatus::AmbiguousTarget);
        assert!(dup.text.contains("x/dup.md") && dup.text.contains("y/dup.md"));
        assert_eq!(
            resolver.expand("a.md", "![[B#^nope]]").status,
            EmbedStatus::MissingBlock
        );
        assert_eq!(
            resolver.expand("a.md", "![[B#No Such Heading]]").status,
            EmbedStatus::MissingHeading
        );
    }

    #[test]
    fn detects_embed_cycles_and_depth_limits() {
        let notes = [
            ("a.md", "01AAAAAAAAAAAAAAAAAAAAAAAA", "A\n![[B]]\n"),
            ("b.md", "01BBBBBBBBBBBBBBBBBBBBBBBB", "B\n![[C]]\n"),
            ("c.md", "01CCCCCCCCCCCCCCCCCCCCCCCC", "C\n![[D]]\n"),
            ("d.md", "01DDDDDDDDDDDDDDDDDDDDDDDD", "D end\n"),
            ("self.md", "01EEEEEEEEEEEEEEEEEEEEEEEE", "self\n![[Self]]\n"),
            ("m1.md", "01FFFFFFFFFFFFFFFFFFFFFFFF", "![[M2]]\n"),
            ("m2.md", "01GGGGGGGGGGGGGGGGGGGGGGGG", "![[M1]]\n"),
        ];
        let graph = graph_for(&notes);
        let lookup = body_lookup(&notes);
        let mut resolver = EmbedResolver::new(&graph, &lookup);
        resolver.max_depth = 2;
        let a = resolver.expand("a.md", "![[B]]");
        assert_eq!(a.status, EmbedStatus::Ok);
        assert_eq!(a.children.len(), 1);
        assert_eq!(a.children[0].status, EmbedStatus::Ok);
        assert_eq!(a.children[0].children.len(), 1);
        assert_eq!(a.children[0].children[0].status, EmbedStatus::DepthLimit);

        let self_embed = resolver.expand("self.md", "![[Self]]");
        assert_eq!(self_embed.status, EmbedStatus::Cycle);
        let mutual = resolver.expand("m1.md", "![[M2]]");
        assert_eq!(mutual.status, EmbedStatus::Ok);
        assert_eq!(mutual.children[0].status, EmbedStatus::Cycle);
        assert!(
            mutual.children[0].text.is_empty(),
            "cycle node must not recurse or dump text"
        );
    }

    #[test]
    fn heading_extraction_matches_core_rules() {
        let body = "# One\nfirst\n## Two\nsecond\n## Three\nthird\n";
        assert_eq!(
            extract_heading_section(body, "One").as_deref(),
            Some("# One\nfirst\n## Two\nsecond\n## Three\nthird")
        );
        assert_eq!(
            extract_heading_section(body, "Two").as_deref(),
            Some("## Two\nsecond")
        );
        assert_eq!(extract_heading_section(body, "Nope"), None);
    }
}
