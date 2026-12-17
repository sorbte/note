use note_core::links::{
    DiagnosticKind, LinkKind, build_link_graph, build_source_doc, extract_links, heading_slug,
};
use note_core::links_store::{
    apply_replacements, backlinks_for, move_replacements_for_source, wikilink_move_replacement,
};

const ID_A: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAA";
const ID_B: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAB";

fn target_a_body() -> &'static str {
    "# Heading One\n\nSome paragraph text with anchor. ^blk-1\n"
}

fn rich_source_body() -> &'static str {
    "\
# Source Heading

[std](a.md#heading-one)
[angle](<a.md#Heading One>)
[[Alpha]]
[[甲|别名显示]]
[[a#Heading One]]
[[Alpha#^blk-1]]
![[Alpha]]
[[Beta#Source Heading]]
[broken](missing.md)
[[Missing Note]]
[[Dup]]
[[Alpha#^nope]]
[[Alpha#Missing Heading]]

Inline code `[[Alpha]]` and `[inside](a.md)` stays untouched.

```markdown
[[Alpha]]
[fenced](a.md)
![[Alpha]]
```
"
}

#[test]
fn graph_resolves_all_link_kinds_and_reports_each_failure() {
    let docs = vec![
        build_source_doc(
            "notes/a.md",
            Some(ID_A.into()),
            "Alpha",
            &["甲".into()],
            target_a_body(),
            false,
        ),
        build_source_doc(
            "notes/b.md",
            Some(ID_B.into()),
            "Beta",
            &[],
            rich_source_body(),
            false,
        ),
        build_source_doc(
            "notes/dupblock.md",
            Some("01ARZ3NDEKTSV4RRFFQ69G5FAC".into()),
            "DupBlock",
            &[],
            "line one ^same\nline two ^same\n",
            false,
        ),
        build_source_doc(
            "dup1/x.md",
            Some("01ARZ3NDEKTSV4RRFFQ69G5FAD".into()),
            "Dup",
            &[],
            "first duplicate title\n",
            false,
        ),
        build_source_doc(
            "dup2/y.md",
            Some("01ARZ3NDEKTSV4RRFFQ69G5FAE".into()),
            "Dup",
            &[],
            "second duplicate title\n",
            false,
        ),
        build_source_doc(
            "cycle/c.md",
            Some("01ARZ3NDEKTSV4RRFFQ69G5FAF".into()),
            "Cycle C",
            &[],
            "![[Cycle D]]\n",
            false,
        ),
        build_source_doc(
            "cycle/d.md",
            Some("01ARZ3NDEKTSV4RRFFQ69G5FAG".into()),
            "Cycle D",
            &[],
            "![[Cycle C]]\n",
            false,
        ),
    ];
    let graph = build_link_graph(&docs);
    assert_eq!(graph.nodes.len(), docs.len());
    assert_eq!(heading_slug("Heading One"), "heading-one");

    let b_links: Vec<_> = graph
        .links
        .iter()
        .filter(|l| l.source_path == "notes/b.md")
        .collect();
    // Only real links, not links inside inline code or fenced code.
    assert!(b_links.iter().all(|link| !link.raw.contains("inside")));
    let resolved_a: Vec<_> = b_links
        .iter()
        .filter(|link| {
            link.resolved
                && link.target_path.as_deref() == Some("notes/a.md")
                && link.target_note != "Dup"
        })
        .collect();
    assert_eq!(
        resolved_a.len(),
        7,
        "std, angle, wiki title, alias, filename, blockref, embed; got {resolved_a:#?}"
    );
    assert!(resolved_a.iter().any(|link| link.kind == LinkKind::Standard
        && link.target_heading.as_deref() == Some("Heading One")));
    assert!(resolved_a.iter().any(
        |link| link.kind == LinkKind::BlockRef && link.target_block.as_deref() == Some("blk-1")
    ));
    assert!(
        resolved_a.iter().any(|link| link.kind == LinkKind::Embed
            && link.target_path.as_deref() == Some("notes/a.md"))
    );

    let backlinks = graph.backlinks("notes/a.md", None);
    assert_eq!(backlinks.len(), 7);
    let block_backlinks = graph.backlinks("notes/a.md", Some("blk-1"));
    assert_eq!(block_backlinks.len(), 1);
    assert_eq!(block_backlinks[0].kind, LinkKind::BlockRef);
    let cloned = backlinks_for(&graph, "notes/a.md", None);
    assert_eq!(cloned.len(), 7);

    let kinds: Vec<DiagnosticKind> = graph.diagnostics.iter().map(|d| d.kind).collect();
    for expected in [
        DiagnosticKind::DuplicateBlockId,
        DiagnosticKind::DuplicateBlockId,
        DiagnosticKind::MissingTarget,
        DiagnosticKind::AmbiguousLink,
        DiagnosticKind::MissingBlock,
        DiagnosticKind::MissingHeading,
        DiagnosticKind::EmbedCycle,
    ] {
        assert!(
            kinds.contains(&expected),
            "missing diagnostic {expected:?}: {kinds:?}"
        );
    }
    let ambiguous = graph
        .links
        .iter()
        .find(|link| link.source_path == "notes/b.md" && link.target_note == "Dup")
        .unwrap();
    assert!(ambiguous.ambiguous && !ambiguous.resolved);
    assert_eq!(ambiguous.candidates, vec!["dup1/x.md", "dup2/y.md"]);
    let block_diag = graph
        .diagnostics
        .iter()
        .find(|diag| diag.kind == DiagnosticKind::MissingBlock)
        .unwrap();
    assert!(block_diag.message.contains("block"));
    let heading_diag = graph
        .diagnostics
        .iter()
        .find(|diag| diag.kind == DiagnosticKind::MissingHeading)
        .unwrap();
    assert!(heading_diag.message.contains("heading"));
    let embed_cycle = graph
        .diagnostics
        .iter()
        .find(|diag| diag.kind == DiagnosticKind::EmbedCycle)
        .unwrap();
    assert!(embed_cycle.message.contains("cycle/c.md"));
    assert!(embed_cycle.message.contains("cycle/d.md"));
    // The resolved graph view excludes unresolved/ambiguous links.
    assert!(graph.edges().all(|edge| edge.resolved));
    assert_eq!(
        graph
            .edges()
            .filter(|edge| edge.kind == LinkKind::Embed && edge.source_path.starts_with("cycle/"))
            .count(),
        2
    );
}

#[test]
fn graph_re_resolves_when_targets_are_added_changed_or_removed() {
    let source = build_source_doc(
        "notes/source.md",
        Some(ID_B.into()),
        "Source",
        &[],
        "See [[Future]] and [[Shared]].\n",
        false,
    );
    let future = build_source_doc(
        "notes/f2.md",
        Some(ID_A.into()),
        "Future",
        &[],
        "future target\n",
        false,
    );
    let shared1 = build_source_doc(
        "one/shared.md",
        Some("01ARZ3NDEKTSV4RRFFQ69G5FAH".into()),
        "Shared",
        &[],
        "one\n",
        false,
    );
    let shared2 = build_source_doc(
        "two/shared.md",
        Some("01ARZ3NDEKTSV4RRFFQ69G5FAJ".into()),
        "Shared",
        &[],
        "two\n",
        false,
    );
    let graph = build_link_graph(std::slice::from_ref(&source));
    assert_eq!(graph.backlinks("notes/f2.md", None).len(), 0);
    assert!(graph.links.iter().all(|link| !link.resolved));

    let graph = build_link_graph(&[source.clone(), future.clone()]);
    assert_eq!(graph.backlinks("notes/f2.md", None).len(), 1);
    assert_eq!(graph.backlinks("one/shared.md", None).len(), 0);

    let graph = build_link_graph(&[
        source.clone(),
        future.clone(),
        shared1.clone(),
        shared2.clone(),
    ]);
    let shared_link = graph
        .links
        .iter()
        .find(|link| link.target_note == "Shared")
        .unwrap();
    assert!(shared_link.ambiguous);
    assert_eq!(
        shared_link.candidates,
        vec!["one/shared.md", "two/shared.md"]
    );

    // Changing the title removes the old title match without touching the source.
    let mut retitled = future.clone();
    retitled.title = "Future Renamed".into();
    let graph = build_link_graph(&[source, retitled, shared1, shared2]);
    assert_eq!(graph.backlinks("notes/f2.md", None).len(), 0);
    assert!(
        !graph
            .links
            .iter()
            .any(|link| link.resolved && link.target_path.as_deref() == Some("notes/f2.md"))
    );
}

#[test]
fn move_replacements_rewrite_inbound_links_and_preserve_anchors_aliases_and_code() {
    let target = build_source_doc(
        "notes/a.md",
        Some(ID_A.into()),
        "Alpha",
        &["甲".into()],
        target_a_body(),
        false,
    );
    let source = build_source_doc(
        "notes/b.md",
        Some(ID_B.into()),
        "Beta",
        &[],
        rich_source_body(),
        false,
    );
    let other = build_source_doc(
        "other.md",
        Some("01ARZ3NDEKTSV4RRFFQ69G5FAK".into()),
        "Other",
        &[],
        "[alpha](notes/a.md)\n",
        false,
    );
    let graph = build_link_graph(&[target.clone(), source.clone(), other]);
    let old_path = "notes/a.md";
    let new_path = "archive/renamed.md";
    let replacements = move_replacements_for_source(&graph, "notes/b.md", old_path, new_path);
    assert_eq!(replacements.len(), 9);
    let rewritten = apply_replacements(&source_body(), replacements).unwrap();
    assert!(
        rewritten.contains("[std](../archive/renamed.md#heading-one)"),
        "{rewritten}"
    );
    assert!(
        rewritten.contains("[angle](<../archive/renamed.md#Heading One>)"),
        "{rewritten}"
    );
    assert!(rewritten.contains("[[renamed]]"), "{rewritten}");
    assert!(rewritten.contains("[[renamed|别名显示]]"), "{rewritten}");
    assert!(rewritten.contains("[[renamed#Heading One]]"), "{rewritten}");
    assert!(rewritten.contains("[[renamed#^blk-1]]"), "{rewritten}");
    assert!(rewritten.contains("[[renamed#^nope]]"), "{rewritten}");
    assert!(
        rewritten.contains("[[renamed#Missing Heading]]"),
        "{rewritten}"
    );
    assert!(rewritten.contains("![[renamed]]"), "{rewritten}");
    assert!(rewritten.contains("[[Beta#Source Heading]]"), "{rewritten}");
    assert!(rewritten.contains("[broken](missing.md)"));
    assert!(rewritten.contains("[[Dup]]"));
    assert!(rewritten.contains("`[[Alpha]]` and `[inside](a.md)`"));
    assert!(rewritten.contains("```markdown\n[[Alpha]]\n[fenced](a.md)\n![[Alpha]]\n```"));

    // After move, rebuilding from the new target resolves all rewritten links.
    let moved_target = build_source_doc(
        new_path,
        Some(ID_A.into()),
        "Alpha",
        &["甲".into()],
        target_a_body(),
        false,
    );
    let updated_source = build_source_doc(
        "notes/b.md",
        Some(ID_B.into()),
        "Beta",
        &[],
        &rewritten,
        false,
    );
    let new_graph = build_link_graph(&[moved_target, updated_source]);
    assert_eq!(new_graph.backlinks(new_path, None).len(), 7);
    assert!(
        new_graph
            .links
            .iter()
            .filter(|link| link.source_path == "notes/b.md"
                && !matches!(link.target_note.as_str(), "Dup" | "Missing Note"))
            .all(|link| link.target_path.is_none()
                || link.target_path.as_deref() == Some(new_path)
                || link.target_note == "Beta")
    );

    // A source in a sibling directory gets a relative path from its own folder.
    let root_graph = build_link_graph(&[
        build_source_doc(
            "notes/a.md",
            Some(ID_A.into()),
            "Alpha",
            &[],
            target_a_body(),
            false,
        ),
        build_source_doc(
            "other.md",
            Some("01ARZ3NDEKTSV4RRFFQ69G5FAK".into()),
            "Other",
            &[],
            "[alpha](notes/a.md)\n",
            false,
        ),
        source,
    ]);
    let root_replacements =
        move_replacements_for_source(&root_graph, "other.md", old_path, "archive/renamed.md");
    let root_rewritten = apply_replacements("[alpha](notes/a.md)\n", root_replacements).unwrap();
    assert_eq!(root_rewritten, "[alpha](archive/renamed.md)\n");
}

fn source_body() -> String {
    rich_source_body().to_string()
}

#[test]
fn wikilink_replacement_forms_and_replacement_validation() {
    let graph = build_link_graph(&[
        build_source_doc("notes/a.md", Some(ID_A.into()), "Alpha", &[], "x\n", false),
        build_source_doc(
            "notes/b.md",
            Some(ID_B.into()),
            "Beta",
            &[],
            "[[Alpha]] [[Alpha|show]] [[Alpha#H]] ![[Alpha#^b]]\n",
            false,
        ),
    ]);
    let links: Vec<_> = graph
        .links
        .iter()
        .filter(|l| l.source_path == "notes/b.md")
        .collect();
    assert_eq!(links.len(), 4);
    assert_eq!(
        wikilink_move_replacement(links[0], "docs/new name.md"),
        "new name"
    );
    assert!(graph.links.iter().any(|l| l.raw == "[[Alpha|show]]"));
    assert_eq!(links[1].kind, LinkKind::Wikilink);
    assert_eq!(links[2].kind, LinkKind::Wikilink);
    assert_eq!(links[3].kind, LinkKind::Embed);
    assert!(
        links[3].target_block.is_none(),
        "missing block in tiny target is unresolved"
    );

    assert_eq!(
        apply_replacements("abcdef", vec![(1, 3, "X".into()), (4, 5, "Y".into())]).unwrap(),
        "aXdYf"
    );
    assert!(apply_replacements("abc", vec![(0, 2, "X".into()), (1, 3, "Y".into())]).is_err());
    assert!(apply_replacements("abc", vec![(0, 4, "X".into())]).is_err());
    assert!(apply_replacements("中文", vec![(1, 2, "X".into())]).is_err());
}

#[test]
fn extract_links_skips_code_and_tracks_exact_target_spans() {
    let body =
        "[text](notes/a.md#Heading) and [[Beta#^blk|alias]]\n`[[NotALink]]`\n```\n[x](a.md)\n```\n";
    let links = extract_links(body);
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].kind, LinkKind::Standard);
    assert_eq!(
        &body[links[0].target_span_start..links[0].target_span_end],
        "notes/a.md#Heading"
    );
    assert_eq!(links[0].anchor.as_deref(), Some("Heading"));
    assert_eq!(links[1].kind, LinkKind::BlockRef);
    assert_eq!(
        &body[links[1].target_span_start..links[1].target_span_end],
        "Beta"
    );
    assert_eq!(links[1].anchor.as_deref(), Some("^blk"));
    assert_eq!(links[1].alias.as_deref(), Some("alias"));
}
