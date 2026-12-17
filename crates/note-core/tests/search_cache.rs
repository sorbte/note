mod common;

use std::fs::{self, FileTimes};
use std::thread;

use chrono::NaiveDate;
use common::{basic_create_input, test_env};
use note_core::index::read_current_generation;
use note_core::model::{
    Actor, CreateInput, FreshnessStatus, NoteKind, NoteStatus, TrustInput, TrustState, UpdateInput,
    WriteContext,
};
use note_core::search::SearchInput;
use note_core::{ErrorCode, NoteService};

fn ctx_ai() -> WriteContext {
    WriteContext::ai(None)
}

fn trust(note: &NoteService, id: &str) {
    let revision = note.read_by_id(id).unwrap().revision;
    note.trust(
        id,
        &revision,
        TrustInput {
            trusted: true,
            basis: Some("reviewed fixture content".into()),
        },
        &ctx_ai(),
    )
    .unwrap();
}

fn create_trusted_verified(
    note: &NoteService,
    title: &str,
    body: &str,
    expires_at: Option<NaiveDate>,
    tags: Vec<String>,
    kind: Option<NoteKind>,
) -> String {
    let created = note
        .create(
            CreateInput {
                title: title.into(),
                body: body.into(),
                verified: true,
                verification_basis: Some("fixture check".into()),
                expires_at,
                tags,
                kind,
                ..CreateInput::default()
            },
            Actor::Ai,
        )
        .unwrap();
    let id = created.note.id.clone();
    trust(note, &id);
    id
}

fn search_all(note: &NoteService, input: SearchInput) -> note_core::search::SearchOutput {
    note.search(&input).unwrap()
}

#[test]
fn omitted_counts_are_computed_per_dimension_with_other_filters_preserved() {
    let env = test_env("UTC");
    let note = &env.note;
    let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
    let fresh =
        create_trusted_verified(note, "Omission fresh", "omission fresh", None, vec![], None);
    let expired = create_trusted_verified(
        note,
        "Omission expired",
        "omission expired",
        Some(today),
        vec![],
        None,
    );
    let archived = create_trusted_verified(
        note,
        "Omission archived",
        "omission archived",
        None,
        vec![],
        None,
    );
    let archived_rev = note.read_by_id(&archived).unwrap().revision;
    note.update(
        &archived,
        &archived_rev,
        UpdateInput {
            status: Some(NoteStatus::Archived),
            ..UpdateInput::default()
        },
        &ctx_ai(),
    )
    .unwrap();
    let untrusted = note
        .create(
            CreateInput {
                title: "Omission untrusted".into(),
                body: "omission untrusted".into(),
                verified: true,
                ..CreateInput::default()
            },
            Actor::Ai,
        )
        .unwrap()
        .note
        .id;

    env.clock.set("2026-12-18T10:00:00Z");
    assert_eq!(
        note.read_by_id(&fresh).unwrap().freshness,
        FreshnessStatus::Fresh
    );
    assert_eq!(
        note.read_by_id(&expired).unwrap().freshness,
        FreshnessStatus::Expired
    );
    assert_eq!(
        note.read_by_id(&archived).unwrap().freshness,
        FreshnessStatus::Inactive
    );
    assert_eq!(
        note.read_by_id(&untrusted).unwrap().trust.effective,
        TrustState::Untrusted
    );

    let base = search_all(
        note,
        SearchInput {
            query: "omission".into(),
            ..SearchInput::default()
        },
    );
    let ids = |out: &note_core::search::SearchOutput| {
        let mut ids: Vec<String> = out
            .results
            .iter()
            .filter_map(|hit| hit.id.clone())
            .collect();
        ids.sort();
        ids
    };
    assert_eq!(ids(&base), vec![fresh.clone()]);
    assert_eq!(base.total_matches, 1);
    assert_eq!(base.omitted_expired, 1);
    assert_eq!(base.omitted_inactive, 1);
    assert_eq!(base.omitted_untrusted, 1);
    assert_eq!(base.today, NaiveDate::from_ymd_opt(2026, 12, 18).unwrap());

    let with_expired = search_all(
        note,
        SearchInput {
            query: "omission".into(),
            include_expired: true,
            ..SearchInput::default()
        },
    );
    assert_eq!(with_expired.results.len(), 2);
    assert!(ids(&with_expired).contains(&expired));
    assert_eq!(with_expired.omitted_expired, 0);
    assert_eq!(with_expired.omitted_inactive, 1);
    assert_eq!(with_expired.omitted_untrusted, 1);
    assert!(
        with_expired
            .results
            .iter()
            .filter(|hit| hit.id.as_deref() == Some(expired.as_str()))
            .all(|hit| hit.warnings.iter().any(|w| w.contains("expired")))
    );

    let with_inactive = search_all(
        note,
        SearchInput {
            query: "omission".into(),
            include_inactive: true,
            ..SearchInput::default()
        },
    );
    assert_eq!(with_inactive.results.len(), 2);
    assert!(ids(&with_inactive).contains(&archived));
    assert_eq!(with_inactive.omitted_inactive, 0);
    assert_eq!(with_inactive.omitted_expired, 1);
    assert_eq!(with_inactive.omitted_untrusted, 1);

    let with_untrusted = search_all(
        note,
        SearchInput {
            query: "omission".into(),
            include_untrusted: true,
            ..SearchInput::default()
        },
    );
    assert_eq!(with_untrusted.results.len(), 2);
    assert!(ids(&with_untrusted).contains(&untrusted));
    assert_eq!(with_untrusted.omitted_untrusted, 0);
    assert_eq!(with_untrusted.omitted_expired, 1);
    assert_eq!(with_untrusted.omitted_inactive, 1);

    let all = search_all(
        note,
        SearchInput {
            query: "omission".into(),
            include_expired: true,
            include_inactive: true,
            include_untrusted: true,
            ..SearchInput::default()
        },
    );
    assert_eq!(all.results.len(), 4);
    assert_eq!(all.omitted_expired, 0);
    assert_eq!(all.omitted_inactive, 0);
    assert_eq!(all.omitted_untrusted, 0);
    assert_eq!(all.total_matches, 4);

    // Tags are ANDed and kind is an additional mandatory filter.
    let tagged1 = create_trusted_verified(
        note,
        "Filter one",
        "filtertarget one",
        None,
        vec!["ops".into(), "rust".into()],
        Some(NoteKind::Project),
    );
    let tagged2 = create_trusted_verified(
        note,
        "Filter two",
        "filtertarget two",
        None,
        vec!["ops".into()],
        Some(NoteKind::Knowledge),
    );
    let tagged3 = create_trusted_verified(
        note,
        "Filter three",
        "filtertarget three",
        None,
        vec!["rust".into()],
        Some(NoteKind::Knowledge),
    );
    let by_tags = search_all(
        note,
        SearchInput {
            query: "filtertarget".into(),
            tags: vec!["ops".into(), "RUST".into()],
            ..SearchInput::default()
        },
    );
    assert_eq!(ids(&by_tags), vec![tagged1.clone()]);
    let by_ops = search_all(
        note,
        SearchInput {
            query: "filtertarget".into(),
            tags: vec!["ops".into()],
            ..SearchInput::default()
        },
    );
    let mut expected = vec![tagged1.clone(), tagged2.clone()];
    expected.sort();
    assert_eq!(ids(&by_ops), expected);
    let by_kind_and_tag = search_all(
        note,
        SearchInput {
            query: "filtertarget".into(),
            tags: vec!["rust".into()],
            kind: Some(NoteKind::Knowledge),
            ..SearchInput::default()
        },
    );
    assert_eq!(ids(&by_kind_and_tag), vec![tagged3]);
    let by_project = search_all(
        note,
        SearchInput {
            query: "filtertarget".into(),
            kind: Some(NoteKind::Project),
            ..SearchInput::default()
        },
    );
    assert_eq!(ids(&by_project), vec![tagged1]);
    let none = search_all(
        note,
        SearchInput {
            query: "filtertarget".into(),
            tags: vec!["does-not-exist".into()],
            ..SearchInput::default()
        },
    );
    assert!(none.results.is_empty());
}

#[test]
fn chinese_code_and_untrusted_syntax_queries_are_safe_and_searchable() {
    let env = test_env("UTC");
    let note = &env.note;
    let id = create_trusted_verified(
        note,
        "中文检索与错误码",
        "中文分词与全文检索：使用 tantivy-jieba。错误码 EADDRINUSE 表示端口已被占用，命令 cargo test --workspace 可以复现。\n\n```sh\nrsync -avz source/ target/\n```",
        None,
        vec!["检索".into()],
        None,
    );
    for query in [
        "中文分词",
        "全文检索",
        "EADDRINUSE",
        "tantivy-jieba",
        "cargo test --workspace",
        "rsync -avz",
    ] {
        let out = search_all(
            note,
            SearchInput {
                query: query.into(),
                ..SearchInput::default()
            },
        );
        assert_eq!(out.results.len(), 1, "query `{query}` should hit; {out:#?}");
        assert_eq!(out.results[0].id.as_deref(), Some(id.as_str()));
        assert!(out.results[0].score > 0.0);
    }
    // QueryParser-like syntax must be tokenized as data, not executed as a query DSL.
    for query in [
        "title:(foo AND bar",
        "foo OR /regex.*/",
        "* AND (missing:clause OR",
        "`EADDRINUSE`",
    ] {
        let result = note.search(&SearchInput {
            query: query.into(),
            ..SearchInput::default()
        });
        assert!(
            result.is_ok(),
            "query `{query}` must not error as QueryParser syntax"
        );
    }
    // Empty query / invalid limit / invalid kind JSON are rejected cleanly.
    let empty = note
        .search(&SearchInput {
            query: "   ".into(),
            ..SearchInput::default()
        })
        .unwrap_err();
    assert_eq!(empty.code, ErrorCode::InvalidInput);
    let bad_limit = note
        .search(&SearchInput {
            query: "x".into(),
            limit: 0,
            ..SearchInput::default()
        })
        .unwrap_err();
    assert_eq!(bad_limit.code, ErrorCode::InvalidInput);
    let no_terms = note
        .search(&SearchInput {
            query: "!!! ???".into(),
            ..SearchInput::default()
        })
        .unwrap_err();
    assert_eq!(no_terms.code, ErrorCode::InvalidInput);
}

#[test]
fn cache_deletion_and_corruption_rebuild_without_touching_markdown() {
    let env = test_env("UTC");
    let note = &env.note;
    let created = note
        .create(
            CreateInput {
                title: "Cache resilience".into(),
                body: "cacheresilience unique token".into(),
                verified: true,
                ..CreateInput::default()
            },
            Actor::Ai,
        )
        .unwrap();
    let id = created.note.id.clone();
    let path = env.vault.join(&created.note.path);
    let original_bytes = fs::read(&path).unwrap();
    trust(note, &id);
    let after_trust_bytes = fs::read(&path).unwrap();
    assert_ne!(original_bytes, after_trust_bytes);

    let baseline = search_all(
        note,
        SearchInput {
            query: "cacheresilience".into(),
            ..SearchInput::default()
        },
    );
    assert_eq!(baseline.results.len(), 1);
    assert_eq!(baseline.results[0].id.as_deref(), Some(id.as_str()));

    // Second reconcile is the stat fast path and is a no-op.
    let no_op = note.reconcile().unwrap();
    assert!(!no_op.changed);
    assert_eq!(no_op.skipped_reads, 1);
    assert_eq!(no_op.read_files, 0);

    // 1. Delete the entire cache.
    fs::remove_dir_all(&note.cache_dir).unwrap();
    assert!(!note.cache_dir.exists());
    let after_delete = search_all(
        note,
        SearchInput {
            query: "cacheresilience".into(),
            ..SearchInput::default()
        },
    );
    assert_eq!(after_delete.results.len(), 1);
    assert_eq!(after_delete.results[0].path, created.note.path);
    assert_eq!(after_delete.results[0].trust.effective, TrustState::Trusted);
    assert_eq!(fs::read(&path).unwrap(), after_trust_bytes);

    // 2. Corrupt CURRENT pointer.
    fs::write(note.cache_dir.join("CURRENT"), b"not-a-generation").unwrap();
    let after_bad_current = search_all(
        note,
        SearchInput {
            query: "cacheresilience".into(),
            ..SearchInput::default()
        },
    );
    assert_eq!(after_bad_current.results.len(), 1);
    assert_eq!(fs::read(&path).unwrap(), after_trust_bytes);

    // 3. Corrupt graph.json of the current generation.
    let old_gen = read_current_generation(&note.cache_dir).unwrap();
    fs::write(
        note.cache_dir.join(&old_gen).join("graph.json"),
        b"{not json",
    )
    .unwrap();
    let after_bad_graph = search_all(
        note,
        SearchInput {
            query: "cacheresilience".into(),
            ..SearchInput::default()
        },
    );
    assert_eq!(after_bad_graph.results.len(), 1);
    let new_gen = read_current_generation(&note.cache_dir).unwrap();
    assert_ne!(old_gen, new_gen);
    assert_eq!(fs::read(&path).unwrap(), after_trust_bytes);

    // 4. Corrupt Tantivy metadata.
    fs::write(
        note.cache_dir
            .join(&new_gen)
            .join("tantivy")
            .join("meta.json"),
        b"{bad",
    )
    .unwrap();
    let after_bad_index = search_all(
        note,
        SearchInput {
            query: "cacheresilience".into(),
            ..SearchInput::default()
        },
    );
    assert_eq!(after_bad_index.results.len(), 1);
    assert_eq!(after_bad_index.results[0].id.as_deref(), Some(id.as_str()));
    assert_eq!(fs::read(&path).unwrap(), after_trust_bytes);

    let status = note.index_status().unwrap();
    assert_eq!(status.documents, 1);
    assert_eq!(status.manifest_entries, 1);
    let rebuilt = note.reindex().unwrap();
    assert_eq!(rebuilt.documents, 1);
    let again = search_all(
        note,
        SearchInput {
            query: "cacheresilience".into(),
            ..SearchInput::default()
        },
    );
    assert_eq!(again.results.len(), 1);
    assert_eq!(again.results[0].id.as_deref(), Some(id.as_str()));
    assert_eq!(fs::read(&path).unwrap(), after_trust_bytes);
}

#[test]
fn index_update_failure_commits_markdown_and_recovers_on_next_reconcile() {
    let env = test_env("UTC");
    let note = &env.note;
    // Make the cache generation path unwritable by placing a regular file at
    // the cache dir; rebuilding must fail without affecting Markdown.
    if let Some(parent) = note.cache_dir.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&note.cache_dir, b"not-a-directory").unwrap();
    let created = note
        .create(
            basic_create_input("Deferred indexing", "first deferred token"),
            Actor::Ai,
        )
        .unwrap();
    assert!(created.note.index_deferred);
    assert!(created.note.warnings.iter().any(|w| w.contains("deferred")));
    let note_path = env.vault.join(&created.note.path);
    assert!(note_path.exists());
    let id = created.note.id.clone();
    assert_eq!(note.read_by_id(&id).unwrap().body, "first deferred token");

    // While the cache is blocked, Markdown updates still commit; search cannot
    // pretend stale cache is current and returns INDEX_UNAVAILABLE.
    let updated = note
        .update(
            &id,
            &created.note.revision,
            UpdateInput {
                append: Some("second deferred token".into()),
                ..UpdateInput::default()
            },
            &ctx_ai(),
        )
        .unwrap();
    assert!(updated.index_deferred);
    assert_eq!(
        note.read_by_id(&id).unwrap().body,
        "first deferred token\n\nsecond deferred token"
    );
    let failed_search = note
        .search(&SearchInput {
            query: "deferred".into(),
            include_untrusted: true,
            ..SearchInput::default()
        })
        .unwrap_err();
    assert_eq!(failed_search.code, ErrorCode::IndexUnavailable);
    assert!(
        fs::read_to_string(&note_path)
            .unwrap()
            .contains("second deferred token")
    );

    // Removing the blocker lets the next search rebuild from Markdown.
    fs::remove_file(&note.cache_dir).unwrap();
    let recovered = search_all(
        note,
        SearchInput {
            query: "second deferred token".into(),
            include_untrusted: true,
            ..SearchInput::default()
        },
    );
    assert_eq!(recovered.results.len(), 1);
    assert_eq!(recovered.results[0].id.as_deref(), Some(id.as_str()));
    assert_eq!(note.index_status().unwrap().documents, 1);
}

#[test]
fn external_edits_duplicate_ids_unmanaged_files_and_strict_hash_checks() {
    let env = test_env("UTC");
    let note = &env.note;
    let created = note
        .create(
            CreateInput {
                title: "External Note".into(),
                body: "originaltoken keep".into(),
                verified: true,
                ..CreateInput::default()
            },
            Actor::Ai,
        )
        .unwrap();
    let id = created.note.id.clone();
    let path = env.vault.join(&created.note.path);
    trust(note, &id);
    let search_default = |query: &str| {
        note.search(&SearchInput {
            query: query.into(),
            ..SearchInput::default()
        })
        .unwrap()
    };
    let search_untrusted = |query: &str| {
        note.search(&SearchInput {
            query: query.into(),
            include_untrusted: true,
            ..SearchInput::default()
        })
        .unwrap()
    };
    assert_eq!(search_default("originaltoken").results.len(), 1);

    // Normal external edit: mtime/size change -> next search sees invalidation.
    let raw = fs::read_to_string(&path)
        .unwrap()
        .replace("originaltoken", "modifiedtoken");
    fs::write(&path, raw).unwrap();
    let default_after = search_default("modifiedtoken");
    assert!(default_after.results.is_empty());
    assert_eq!(default_after.omitted_untrusted, 1);
    let untrusted_after = search_untrusted("modifiedtoken");
    assert_eq!(untrusted_after.results.len(), 1);
    assert_eq!(
        untrusted_after.results[0].trust.effective,
        TrustState::Untrusted
    );
    assert_eq!(
        untrusted_after.results[0].trust.invalid_reason,
        Some(note_core::model::TrustInvalidReason::BodyChanged)
    );
    assert!(
        untrusted_after.results[0]
            .warnings
            .iter()
            .any(|w| w.contains("body changed"))
    );
    let read = note.read_by_id(&id).unwrap();
    assert_eq!(read.trust.effective, TrustState::Untrusted);
    assert_eq!(read.trust.declared, TrustState::Trusted);
    assert!(
        read.warnings
            .iter()
            .any(|w| w.contains("TRUST INVALIDATED"))
    );

    // Re-trust after external edit restores default search.
    let revision = read.revision;
    note.trust(
        &id,
        &revision,
        TrustInput {
            trusted: true,
            basis: Some("re-reviewed external change".into()),
        },
        &ctx_ai(),
    )
    .unwrap();
    assert_eq!(search_default("modifiedtoken").results.len(), 1);

    // Extreme case: same size and preserved mtime defeat the fast path. The
    // fast search still sees the old snapshot; doctor --check / strict
    // reconcile must hash every file and repair it.
    let old_mtime = fs::metadata(&path).unwrap().modified().unwrap();
    let raw = fs::read_to_string(&path).unwrap();
    assert_eq!(raw.matches("keep").count(), 1);
    fs::write(&path, raw.replace("keep", "kept")).unwrap();
    let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_times(FileTimes::new().set_modified(old_mtime))
        .unwrap();
    drop(file);
    // Candidate selection still uses the stale fast-path snapshot, but final
    // source revalidation refuses to return it as trusted and reports a warning.
    let fast = search_default("modifiedtoken");
    assert!(
        fast.results.is_empty(),
        "must not return stale trusted content"
    );
    assert_eq!(
        fast.omitted_untrusted, 0,
        "omitted counts come from the stale snapshot"
    );
    assert!(
        fast.warnings
            .iter()
            .any(|w| w.contains("no longer effectively trusted"))
    );
    let fast_with_untrusted = search_untrusted("modifiedtoken");
    assert_eq!(fast_with_untrusted.results.len(), 1);
    assert_eq!(
        fast_with_untrusted.results[0].trust.effective,
        TrustState::Untrusted
    );
    assert_eq!(
        fast_with_untrusted.results[0].trust.invalid_reason,
        Some(note_core::model::TrustInvalidReason::BodyChanged)
    );

    let strict = note.reconcile_strict().unwrap();
    assert!(strict.strict_hash);
    assert!(strict.changed);
    assert_eq!(strict.read_files, 1);
    let after_strict = search_default("modifiedtoken");
    assert!(after_strict.results.is_empty());
    assert_eq!(after_strict.omitted_untrusted, 1);
    let untrusted = search_untrusted("modifiedtoken");
    assert_eq!(untrusted.results[0].trust.effective, TrustState::Untrusted);

    // Re-trust and do the same trick again; doctor --check must catch it.
    let revision = note.read_by_id(&id).unwrap().revision;
    note.trust(
        &id,
        &revision,
        TrustInput {
            trusted: true,
            basis: Some("reviewed kePt content".into()),
        },
        &ctx_ai(),
    )
    .unwrap();
    let old_mtime = fs::metadata(&path).unwrap().modified().unwrap();
    let raw = fs::read_to_string(&path).unwrap();
    fs::write(&path, raw.replace("kept", "kep2")).unwrap();
    let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_times(FileTimes::new().set_modified(old_mtime))
        .unwrap();
    drop(file);
    let report = note_core::doctor::run_doctor(note, true).unwrap();
    assert!(report.strict_hash);
    assert_eq!(report.summary.trust_invalidated, 1);
    assert!(report.trust_invalidated_paths.contains(&created.note.path));
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue.kind == "trust_invalidated")
    );
    assert!(search_default("modifiedtoken").results.is_empty());

    // Duplicate stable ids are surfaced, never guessed.
    let copy_path = env.vault.join("notes").join("copy-of-external.md");
    fs::copy(&path, &copy_path).unwrap();
    let ambiguous = note.read_by_id(&id).unwrap_err();
    assert_eq!(ambiguous.code, ErrorCode::AmbiguousId);
    let report = note_core::doctor::run_doctor(note, false).unwrap();
    assert_eq!(report.summary.duplicate_ids, 1);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue.kind == "duplicate_id")
    );
    fs::remove_file(&copy_path).unwrap();

    // Unmanaged Markdown: readable by path, best-effort indexed, never trusted.
    let unmanaged_path = env.vault.join("notes").join("unmanaged.md");
    fs::write(
        &unmanaged_path,
        "# Unmanaged Title\n\nunmanaged secret token\n",
    )
    .unwrap();
    let unmanaged_read = note.read_by_path("notes/unmanaged.md").unwrap();
    assert!(unmanaged_read.unmanaged);
    assert!(unmanaged_read.metadata.is_none());
    assert_eq!(unmanaged_read.trust.effective, TrustState::Untrusted);
    assert_eq!(unmanaged_read.freshness, FreshnessStatus::Unverified);
    assert!(
        unmanaged_read
            .warnings
            .iter()
            .any(|w| w.contains("unmanaged"))
    );
    assert!(search_default("unmanaged secret").results.is_empty());
    let unmanaged_hits = search_untrusted("unmanaged secret");
    assert_eq!(
        unmanaged_hits.results.len(),
        1,
        "{:#?}",
        unmanaged_hits.results
    );
    assert!(unmanaged_hits.results[0].unmanaged);
    assert_eq!(unmanaged_hits.results[0].id, None);
    let report = note_core::doctor::run_doctor(note, false).unwrap();
    assert!(report.summary.unmanaged >= 1);
    assert!(report.issues.iter().any(|issue| issue.kind == "unmanaged"));

    // External rename is detected as the same id at a new path.
    let moved = note
        .create(
            CreateInput {
                title: "External Move".into(),
                body: "externallymoved unique token".into(),
                verified: true,
                ..CreateInput::default()
            },
            Actor::Ai,
        )
        .unwrap();
    let moved_id = moved.note.id.clone();
    trust(note, &moved_id);
    let old_full = env.vault.join(&moved.note.path);
    let new_rel = "notes/renamed-external.md";
    let new_full = env.vault.join(new_rel);
    fs::rename(&old_full, &new_full).unwrap();
    let hit = note
        .search(&SearchInput {
            query: "externallymoved".into(),
            ..SearchInput::default()
        })
        .unwrap();
    assert_eq!(hit.results.len(), 1);
    assert_eq!(hit.results[0].path, new_rel);
    assert_eq!(hit.results[0].id.as_deref(), Some(moved_id.as_str()));
    assert_eq!(note.read_by_id(&moved_id).unwrap().path, new_rel);
    assert!(
        !note
            .graph()
            .unwrap()
            .nodes
            .iter()
            .any(|node| node.path == moved.note.path)
    );

    // External delete removes the file and the next reconcile removes its index document.
    fs::remove_file(&new_full).unwrap();
    let after_delete = note
        .search(&SearchInput {
            query: "externallymoved".into(),
            ..SearchInput::default()
        })
        .unwrap();
    assert!(after_delete.results.is_empty());
    assert!(
        !note
            .graph()
            .unwrap()
            .nodes
            .iter()
            .any(|node| node.path == new_rel)
    );

    // Broken link diagnostics for doctor.
    note.create(
        CreateInput {
            title: "Broken Linker".into(),
            body: "[missing](does-not-exist.md)".into(),
            verified: true,
            ..CreateInput::default()
        },
        Actor::Ai,
    )
    .unwrap();
    let report = note_core::doctor::run_doctor(note, false).unwrap();
    assert!(report.summary.broken_links >= 1);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue.kind == "broken_link")
    );
}

#[test]
fn concurrent_writers_with_the_same_revision_allow_exactly_one_update() {
    let env = test_env("UTC");
    let note = &env.note;
    let created = note
        .create(basic_create_input("Concurrent", "base body"), Actor::Ai)
        .unwrap();
    let id = created.note.id.clone();
    let revision = created.note.revision.clone();
    let mut handles = Vec::new();
    for index in 0..2 {
        let note = note.clone();
        let id = id.clone();
        let revision = revision.clone();
        handles.push(thread::spawn(move || {
            let body = format!("writer-{index}-body");
            note.update(
                &id,
                &revision,
                UpdateInput {
                    body: Some(body.clone()),
                    ..UpdateInput::default()
                },
                &WriteContext::ai(None),
            )
            .map(|view| (view, body))
            .map_err(|err| err.code)
        }));
    }
    let results: Vec<_> = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect();
    let successes = results.iter().filter(|result| result.is_ok()).count();
    let conflicts = results
        .iter()
        .filter(|result| matches!(result, Err(ErrorCode::RevisionConflict)))
        .count();
    assert_eq!(successes, 1, "{results:?}");
    assert_eq!(conflicts, 1, "{results:?}");
    let winner_body = results
        .iter()
        .find_map(|result| result.as_ref().ok().map(|(_, body)| body.clone()))
        .unwrap();
    let winner_revision = results
        .iter()
        .find_map(|result| result.as_ref().ok().map(|(view, _)| view.revision.clone()))
        .unwrap();
    let read = note.read_by_id(&id).unwrap();
    assert_eq!(read.body, winner_body);
    assert_eq!(read.revision, winner_revision);
}
