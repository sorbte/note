//! Link-graph view model and layout (pure logic, rendered by egui).
//!
//! The graph is always derived from [`note_core::links::LinkGraph`]
//! (`NoteService::graph`); layout preference and filters come from
//! `UiSettings` / the graph toolbar. Positions are normalized into `[0, 1]` so
//! the UI can paint them into any rectangle.

use std::collections::{HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, TAU};

use note_core::links::{LinkGraph, LinkKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GraphLayout {
    /// Persisted key `"circle"` is kept for settings compatibility; the 3D
    /// star view renders this as a free, hub-less force-directed chain cloud.
    #[default]
    Circle,
    Grid,
}

impl GraphLayout {
    /// Parse `UiSettings.graph_layout` (`"circle"` historical default, or `"grid"`).
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "grid" => Self::Grid,
            _ => Self::Circle,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Circle => "circle",
            Self::Grid => "grid",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Circle => "自由链式",
            Self::Grid => "网格布局",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphFilter {
    pub layout: GraphLayout,
    pub show_isolated: bool,
    pub show_broken: bool,
    pub tag: String,
    /// When true, show only the current note and its direct neighbors.
    pub neighborhood: bool,
}

impl Default for GraphFilter {
    fn default() -> Self {
        Self {
            layout: GraphLayout::Circle,
            show_isolated: true,
            show_broken: true,
            tag: String::new(),
            neighborhood: false,
        }
    }
}

impl GraphFilter {
    pub fn from_settings(
        graph_layout: &str,
        show_isolated: bool,
        show_broken: bool,
        tag: &str,
        neighborhood: bool,
    ) -> Self {
        Self {
            layout: GraphLayout::parse(graph_layout),
            show_isolated,
            show_broken,
            tag: tag.trim().to_string(),
            neighborhood,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GraphViewNode {
    pub path: String,
    pub id: Option<String>,
    pub title: String,
    /// Normalized position in `[0, 1]`.
    pub x: f32,
    pub y: f32,
    pub isolated: bool,
    pub has_broken: bool,
    pub degree: usize,
    pub is_focus: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphViewEdge {
    pub from: String,
    pub to: String,
    pub kind: LinkKind,
    /// Number of links merged into this edge.
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenRef {
    pub source_path: String,
    pub raw: String,
    pub status: &'static str,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GraphViewData {
    pub nodes: Vec<GraphViewNode>,
    pub edges: Vec<GraphViewEdge>,
    pub broken: Vec<BrokenRef>,
    pub total_nodes: usize,
    pub hidden_isolated: usize,
    pub layout: GraphLayout,
}

/// Compute normalized 2D node positions for the view-model only. The native
/// 3D star view has its own free 3D layout in `ui_graph`; this fallback is
/// retained for data inspection and older callers/tests.
pub fn layout_positions(layout: GraphLayout, count: usize) -> Vec<(f32, f32)> {
    if count == 0 {
        return Vec::new();
    }
    if count == 1 {
        return vec![(0.5, 0.5)];
    }
    match layout {
        GraphLayout::Circle => (0..count)
            .map(|i| {
                let angle = -FRAC_PI_2 + TAU * (i as f32) / (count as f32);
                (0.5 + 0.36 * angle.cos(), 0.5 + 0.36 * angle.sin())
            })
            .collect(),
        GraphLayout::Grid => {
            let cols = (count as f32).sqrt().ceil().max(1.0) as usize;
            let rows = count.div_ceil(cols.max(1));
            (0..count)
                .map(|i| {
                    let row = i / cols;
                    let col = i % cols;
                    (
                        (col as f32 + 0.5) / cols as f32,
                        (row as f32 + 0.5) / rows as f32,
                    )
                })
                .collect()
        }
    }
}

/// Build the visible graph view for the given filter.
///
/// * `current_path` is the currently open note (focus/highlight, and the
///   center of the neighborhood view).
/// * `tags_by_path` supplies note tags for the tag filter.
pub fn build_graph_view(
    graph: &LinkGraph,
    tags_by_path: &HashMap<String, Vec<String>>,
    filter: &GraphFilter,
    current_path: Option<&str>,
) -> GraphViewData {
    let tag = filter.tag.trim().trim_start_matches('#').to_lowercase();
    let candidate: HashSet<&str> = graph
        .nodes
        .iter()
        .filter(|node| {
            tag.is_empty()
                || tags_by_path
                    .get(&node.path)
                    .is_some_and(|tags| tags.iter().any(|t| t.to_lowercase() == tag))
        })
        .map(|node| node.path.as_str())
        .collect();

    // Resolved edges between candidate nodes (self-links do not contribute).
    let all_edges: Vec<(&str, &str, LinkKind)> = graph
        .links
        .iter()
        .filter_map(|link| {
            if !link.resolved {
                return None;
            }
            let target = link.target_path.as_deref()?;
            if link.source_path == target {
                return None;
            }
            if candidate.contains(link.source_path.as_str()) && candidate.contains(target) {
                Some((link.source_path.as_str(), target, link.kind))
            } else {
                None
            }
        })
        .collect();

    let focus_path: Option<String> = current_path
        .filter(|p| candidate.contains(*p))
        .map(|p| p.to_string());

    let active: HashSet<&str> = if filter.neighborhood {
        match &focus_path {
            Some(focus) => {
                let mut keep: HashSet<&str> = HashSet::new();
                keep.insert(focus.as_str());
                for (from, to, _) in &all_edges {
                    if from == &focus.as_str() {
                        keep.insert(to);
                    } else if to == &focus.as_str() {
                        keep.insert(from);
                    }
                }
                keep.into_iter().filter(|p| candidate.contains(p)).collect()
            }
            None => HashSet::new(),
        }
    } else {
        candidate.clone()
    };

    let active_edges: Vec<(&str, &str, LinkKind)> = all_edges
        .iter()
        .filter(|(from, to, _)| active.contains(from) && active.contains(to))
        .copied()
        .collect();

    let mut degree: HashMap<&str, usize> = HashMap::new();
    for (from, to, _) in &active_edges {
        *degree.entry(from).or_default() += 1;
        *degree.entry(to).or_default() += 1;
    }

    // Broken / unresolved links from active source notes.
    let mut broken_refs: Vec<BrokenRef> = Vec::new();
    let mut broken_sources: HashSet<&str> = HashSet::new();
    if filter.show_broken {
        for link in &graph.links {
            if link.resolved {
                continue;
            }
            if active.contains(link.source_path.as_str()) {
                broken_sources.insert(link.source_path.as_str());
                broken_refs.push(BrokenRef {
                    source_path: link.source_path.clone(),
                    raw: link.raw.clone(),
                    status: link.status_label(),
                });
            }
        }
    }

    let kept: Vec<&note_core::links::GraphNode> = graph
        .nodes
        .iter()
        .filter(|node| active.contains(node.path.as_str()))
        .filter(|node| {
            let is_focus = current_path == Some(node.path.as_str());
            let deg = degree.get(node.path.as_str()).copied().unwrap_or(0);
            filter.show_isolated || deg > 0 || (filter.neighborhood && is_focus)
        })
        .collect();

    let hidden_isolated = active.len().saturating_sub(kept.len());
    let kept_paths: HashSet<&str> = kept.iter().map(|node| node.path.as_str()).collect();
    broken_refs.retain(|b| kept_paths.contains(b.source_path.as_str()));

    let positions = layout_positions(filter.layout, kept.len());
    let nodes: Vec<GraphViewNode> = kept
        .iter()
        .enumerate()
        .map(|(idx, node)| {
            let deg = degree.get(node.path.as_str()).copied().unwrap_or(0);
            GraphViewNode {
                path: node.path.clone(),
                id: node.id.clone(),
                title: node.title.clone(),
                x: positions[idx].0,
                y: positions[idx].1,
                isolated: deg == 0,
                has_broken: broken_sources.contains(node.path.as_str()),
                degree: deg,
                is_focus: current_path == Some(node.path.as_str()),
            }
        })
        .collect();

    // Merge parallel edges of the same kind (LinkKind is not Hash, so key by name).
    let mut merged: HashMap<(String, String, &'static str), (LinkKind, usize)> = HashMap::new();
    for (from, to, kind) in &active_edges {
        if kept_paths.contains(from) && kept_paths.contains(to) {
            let entry = merged
                .entry(((*from).to_string(), (*to).to_string(), kind.as_str()))
                .or_insert((*kind, 0));
            entry.1 += 1;
        }
    }
    let mut edges: Vec<GraphViewEdge> = merged
        .into_iter()
        .map(|((from, to, _), (kind, count))| GraphViewEdge {
            from,
            to,
            kind,
            count,
        })
        .collect();
    edges.sort_by(|a, b| {
        a.from
            .cmp(&b.from)
            .then_with(|| a.to.cmp(&b.to))
            .then_with(|| a.kind.as_str().cmp(b.kind.as_str()))
    });
    broken_refs.sort_by(|a, b| {
        a.source_path
            .cmp(&b.source_path)
            .then_with(|| a.raw.cmp(&b.raw))
    });

    GraphViewData {
        nodes,
        edges,
        broken: broken_refs,
        total_nodes: graph.nodes.len(),
        hidden_isolated,
        layout: filter.layout,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use note_core::links::{SourceDoc, build_link_graph};

    fn doc(path: &str, title: &str, body: &str) -> SourceDoc {
        SourceDoc {
            path: path.to_string(),
            id: Some(format!("id-{path}")),
            title: title.to_string(),
            aliases: vec![],
            blocks: note_core::links::extract_blocks(body),
            headings: note_core::links::extract_headings(body),
            links: note_core::links::extract_links(body),
            unmanaged: false,
        }
    }

    fn sample_graph() -> LinkGraph {
        // a <-> b, b -> c, c links to a missing note, c has no inbound? c has inbound from b.
        // isolated: d. e has only a broken link.
        let docs = vec![
            doc("a.md", "A", "See [[B]] and [[D]]\n"),
            doc("b.md", "B", "Back to [[A]] and forward [C](c.md)\n"),
            doc("c.md", "C", "broken [[Missing Note]]\n"),
            doc("d.md", "D", "no links out\n"),
            doc("e.md", "E", "only broken [[Ghost]]\n"),
            doc("f.md", "F", "no links at all\n"),
        ];
        build_link_graph(&docs)
    }

    fn tags() -> HashMap<String, Vec<String>> {
        let mut map = HashMap::new();
        map.insert("a.md".to_string(), vec!["rust".to_string()]);
        map.insert(
            "b.md".to_string(),
            vec!["rust".to_string(), "async".to_string()],
        );
        map.insert("c.md".to_string(), vec!["other".to_string()]);
        map.entry("d.md".to_string()).or_insert_with(Vec::new);
        map
    }

    #[test]
    fn layout_preferences_and_positions() {
        assert_eq!(GraphLayout::parse("circle"), GraphLayout::Circle);
        assert_eq!(GraphLayout::parse("grid"), GraphLayout::Grid);
        assert_eq!(GraphLayout::parse("something-else"), GraphLayout::Circle);
        assert_eq!(GraphLayout::Grid.as_str(), "grid");
        assert_eq!(GraphLayout::Circle.label(), "自由链式");

        for layout in [GraphLayout::Circle, GraphLayout::Grid] {
            let positions = layout_positions(layout, 12);
            assert_eq!(positions.len(), 12);
            let mut seen = HashSet::new();
            for (x, y) in &positions {
                assert!(
                    (0.0..=1.0).contains(x) && (0.0..=1.0).contains(y),
                    "{layout:?} {x} {y}"
                );
                assert!(
                    seen.insert((x.to_bits(), y.to_bits())),
                    "duplicate position for {layout:?}"
                );
            }
        }
        assert_eq!(layout_positions(GraphLayout::Circle, 1), vec![(0.5, 0.5)]);
        let grid = layout_positions(GraphLayout::Grid, 5);
        // 5 nodes -> 3 columns x 2 rows; first row has 3, second row 2.
        assert!((grid[0].0 - 1.0 / 6.0).abs() < 1e-5);
        assert!((grid[3].1 - 0.75).abs() < 1e-5);
        let circle = layout_positions(GraphLayout::Circle, 4);
        for (x, y) in circle {
            let r = ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt();
            assert!((r - 0.36).abs() < 1e-4, "circle radius {r}");
        }
    }

    #[test]
    fn graph_view_filters_isolated_broken_and_tags() {
        let graph = sample_graph();
        let filter = GraphFilter::default();
        let view = build_graph_view(&graph, &tags(), &filter, Some("a.md"));
        assert_eq!(view.total_nodes, 6);
        // All nodes shown with show_isolated = true. d has an inbound link from
        // a, c has an inbound link from b; only e (broken only) and f are isolated.
        assert_eq!(view.nodes.len(), 6);
        let isolated: Vec<&str> = view
            .nodes
            .iter()
            .filter(|n| n.isolated)
            .map(|n| n.path.as_str())
            .collect();
        assert_eq!(isolated, vec!["e.md", "f.md"]);
        let a = view.nodes.iter().find(|n| n.path == "a.md").unwrap();
        assert!(a.is_focus);
        // a -> b, b -> a and a -> d are all incident links.
        assert_eq!(a.degree, 3);
        let c = view.nodes.iter().find(|n| n.path == "c.md").unwrap();
        assert!(c.has_broken);
        assert_eq!(view.broken.len(), 2, "c -> Missing Note and e -> Ghost");
        assert!(
            view.edges
                .iter()
                .any(|e| e.from == "a.md" && e.to == "b.md" && e.kind == LinkKind::Wikilink)
        );
        assert!(
            view.edges
                .iter()
                .any(|e| e.from == "b.md" && e.to == "c.md" && e.kind == LinkKind::Standard)
        );

        // Hide isolated nodes.
        let no_iso = build_graph_view(
            &graph,
            &tags(),
            &GraphFilter {
                show_isolated: false,
                ..GraphFilter::default()
            },
            Some("a.md"),
        );
        let paths: Vec<&str> = no_iso.nodes.iter().map(|n| n.path.as_str()).collect();
        assert_eq!(paths, vec!["a.md", "b.md", "c.md", "d.md"]);
        assert_eq!(no_iso.hidden_isolated, 2);
        assert!(no_iso.edges.iter().all(|e| !e.from.starts_with("e.")));
        assert!(
            no_iso.broken.iter().all(|b| b.source_path != "e.md"),
            "broken refs of hidden nodes are hidden too"
        );
        assert_eq!(no_iso.broken.len(), 1);

        // Hide broken links.
        let no_broken = build_graph_view(
            &graph,
            &tags(),
            &GraphFilter {
                show_broken: false,
                ..GraphFilter::default()
            },
            None,
        );
        assert!(no_broken.broken.is_empty());
        assert!(no_broken.nodes.iter().all(|n| !n.has_broken));

        // Tag filter.
        let rust_only = build_graph_view(
            &graph,
            &tags(),
            &GraphFilter {
                tag: "rust".into(),
                ..GraphFilter::default()
            },
            Some("a.md"),
        );
        let paths: Vec<&str> = rust_only.nodes.iter().map(|n| n.path.as_str()).collect();
        assert_eq!(paths, vec!["a.md", "b.md"]);
        assert_eq!(rust_only.edges.len(), 2, "a<->b wikilinks, c excluded");
        let none = build_graph_view(
            &graph,
            &tags(),
            &GraphFilter {
                tag: "nonexistent".into(),
                ..GraphFilter::default()
            },
            None,
        );
        assert!(none.nodes.is_empty());
        assert!(none.edges.is_empty());
    }

    #[test]
    fn neighborhood_shows_focus_and_direct_neighbors_only() {
        let graph = sample_graph();
        let filter = GraphFilter {
            neighborhood: true,
            ..GraphFilter::default()
        };
        let view = build_graph_view(&graph, &tags(), &filter, Some("a.md"));
        let mut paths: Vec<&str> = view.nodes.iter().map(|n| n.path.as_str()).collect();
        paths.sort();
        // a is linked with b and d (a -> d); c is beyond b so excluded.
        assert_eq!(paths, vec!["a.md", "b.md", "d.md"]);
        assert!(view.nodes.iter().any(|n| n.path == "a.md" && n.is_focus));
        assert_eq!(view.edges.len(), 3, "a->b, b->a, a->d");

        // With show_isolated = false the focused note is still kept.
        let focused_only = build_graph_view(
            &graph,
            &tags(),
            &GraphFilter {
                neighborhood: true,
                show_isolated: false,
                ..GraphFilter::default()
            },
            Some("f.md"),
        );
        assert_eq!(focused_only.nodes.len(), 1);
        assert_eq!(focused_only.nodes[0].path, "f.md");
        assert!(focused_only.nodes[0].isolated && focused_only.nodes[0].is_focus);

        // Without a current note the neighborhood is empty.
        let empty = build_graph_view(&graph, &tags(), &filter, None);
        assert!(empty.nodes.is_empty());
    }

    #[test]
    fn graph_filter_from_settings_parses_ui_settings_fields() {
        let filter = GraphFilter::from_settings("grid", false, false, " #Rust ", true);
        assert_eq!(filter.layout, GraphLayout::Grid);
        assert!(!filter.show_isolated);
        assert!(!filter.show_broken);
        assert_eq!(filter.tag, "#Rust");
        assert!(filter.neighborhood);
        let default = GraphFilter::from_settings("circle", true, true, "", false);
        assert_eq!(default, GraphFilter::default());
    }
}
