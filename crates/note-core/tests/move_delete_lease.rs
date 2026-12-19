mod common;

use std::fs;

use common::{basic_create_input, test_env};
use note_core::clock::format_utc;
use note_core::doctor::run_doctor;
use note_core::model::{
    Actor, CreateInput, FreshnessStatus, MoveInput, TrustInput, TrustState, UpdateInput,
    WriteContext,
};
use note_core::search::SearchInput;
use note_core::{ErrorCode, NoteService};

fn ai_ctx(token: Option<String>) -> WriteContext {
    WriteContext::ai(token)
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
        &ai_ctx(None),
    )
    .unwrap();
}

fn verified_input(title: &str, body: &str, path: Option<&str>) -> CreateInput {
    CreateInput {
        title: title.into(),
        body: body.into(),
        verified: true,
        verification_basis: Some("fixture verification".into()),
        path: path.map(ToOwned::to_owned),
        ..CreateInput::default()
    }
}

#[test]
fn move_rewrites_inbound_links_preserves_target_bytes_and_reports_failures_via_doctor() {
    let env = test_env("UTC");
    let note = &env.note;
    let target = note
        .create(
            verified_input(
                "Target Note",
                "# Section\n\nBlock paragraph text. ^blk-1\n",
                Some("folder/orig/target.md"),
            ),
            Actor::Ai,
        )
        .unwrap();
    let target_id = target.note.id.clone();
    trust(note, &target_id);
    let target_rev = note.read_by_id(&target_id).unwrap().revision;

    let source = note
        .create(
            verified_input(
                "Source Note",
                "# Source\n\n[standard](../folder/orig/target.md#section)\n[[Target Note]]\n[[target]]\n[[Target Note#^blk-1]]\n![[Target Note]]\n",
                Some("notes/source.md"),
            ),
            Actor::Ai,
        )
        .unwrap();
    let source_id = source.note.id.clone();
    trust(note, &source_id);
    assert_eq!(
        note.read_by_id(&source_id).unwrap().trust.effective,
        TrustState::Trusted
    );

    let sibling = note
        .create(
            verified_input(
                "Sibling",
                "sibling untouched",
                Some("folder/orig/sibling.md"),
            ),
            Actor::Ai,
        )
        .unwrap();
    let sibling_path = env.vault.join(&sibling.note.path);
    let sibling_bytes = fs::read(&sibling_path).unwrap();
    fs::create_dir_all(env.vault.join("assets")).unwrap();
    let attachment = env.vault.join("assets").join("pic.png");
    fs::write(&attachment, b"attachment-bytes").unwrap();

    let target_bytes_before = fs::read(env.vault.join("folder/orig/target.md")).unwrap();
    let old_source_body = note.read_by_id(&source_id).unwrap().body;
    let result = note
        .move_note(
            MoveInput {
                id: target_id.clone(),
                expected_revision: target_rev.clone(),
                new_path: "folder/new/renamed.md".into(),
                update_backlinks: true,
            },
            &ai_ctx(None),
        )
        .unwrap();
    assert_eq!(result.id, target_id);
    assert_eq!(result.old_path, "folder/orig/target.md");
    assert_eq!(result.new_path, "folder/new/renamed.md");
    assert_eq!(
        result.revision, target_rev,
        "moving preserves revision and bytes"
    );
    assert_eq!(result.backlinks.updated, vec!["notes/source.md"]);
    assert!(result.backlinks.failed.is_empty());
    assert!(!result.index_deferred);
    assert_eq!(result.freshness, FreshnessStatus::Fresh);
    assert_eq!(result.trust.effective, TrustState::Trusted);
    assert_eq!(result.metadata.id, target_id);

    assert!(!env.vault.join("folder/orig/target.md").exists());
    assert_eq!(
        fs::read(env.vault.join("folder/new/renamed.md")).unwrap(),
        target_bytes_before,
        "moved note bytes must remain identical"
    );
    assert_eq!(fs::read(&sibling_path).unwrap(), sibling_bytes);
    assert_eq!(fs::read(&attachment).unwrap(), b"attachment-bytes");

    let source_after = note.read_by_path("notes/source.md").unwrap();
    let new_source_body = source_after.body.clone();
    assert_ne!(new_source_body, old_source_body);
    assert!(new_source_body.contains("[standard](../folder/new/renamed.md#section)"));
    // Two plain wikilinks (title and filename forms) plus the embed form.
    assert_eq!(new_source_body.matches("[[renamed]]").count(), 3);
    assert!(new_source_body.contains("[[renamed#^blk-1]]"));
    assert!(new_source_body.contains("![[renamed]]"));
    assert!(!new_source_body.contains("[[Target Note]]"));
    assert!(!new_source_body.contains("[[target]]"));
    // The source note's body changed as part of note's link rewrite, so its
    // previous trust review is explicitly invalidated and cleared.
    assert_eq!(source_after.trust.effective, TrustState::Untrusted);
    assert_eq!(source_after.trust.declared, TrustState::Untrusted);
    assert_eq!(
        source_after.metadata.as_ref().unwrap().trust_reviewed_at,
        None
    );

    let target_after = note.read_by_id(&target_id).unwrap();
    assert_eq!(target_after.path, "folder/new/renamed.md");
    assert_eq!(target_after.revision, target_rev);
    assert_eq!(target_after.trust.effective, TrustState::Trusted);
    assert_eq!(target_after.freshness, FreshnessStatus::Fresh);

    let hit = note
        .search(&SearchInput {
            query: "Block paragraph text".into(),
            ..SearchInput::default()
        })
        .unwrap();
    assert_eq!(hit.results.len(), 1);
    assert_eq!(hit.results[0].path, "folder/new/renamed.md");

    let block_backlinks = note.backlinks(&target_id, Some("blk-1")).unwrap();
    assert_eq!(block_backlinks.target_path, "folder/new/renamed.md");
    assert_eq!(block_backlinks.backlinks.len(), 1);
    assert_eq!(block_backlinks.backlinks[0].source_path, "notes/source.md");
    assert_eq!(note.backlinks(&target_id, None).unwrap().backlinks.len(), 5);
    let graph = note.graph().unwrap();
    assert!(
        graph
            .edges()
            .any(|edge| edge.source_path == "notes/source.md"
                && edge.target_path.as_deref() == Some("folder/new/renamed.md"))
    );
    let report = run_doctor(note, false).unwrap();
    assert_eq!(report.summary.broken_links, 0, "{:#?}", report.issues);
    assert_eq!(report.summary.missing_blocks, 0);
    assert_eq!(report.summary.embed_cycles, 0);
    assert_eq!(report.summary.issues, 0, "{:#?}", report.issues);

    // Retrying the move at its target with the same id/revision is idempotent success.
    let retry = note
        .move_note(
            MoveInput {
                id: target_id.clone(),
                expected_revision: target_rev.clone(),
                new_path: "folder/new/renamed.md".into(),
                update_backlinks: true,
            },
            &ai_ctx(None),
        )
        .unwrap();
    assert_eq!(retry.old_path, retry.new_path);
    assert!(retry.backlinks.updated.is_empty());

    // Target conflict, bad path, and stale revision do not move the file.
    for (new_path, expected_code) in [
        ("folder/orig/sibling.md", ErrorCode::TargetExists),
        ("../escape.md", ErrorCode::PathOutsideVault),
        (".note/evil.md", ErrorCode::PathOutsideVault),
        ("folder/new/no-extension", ErrorCode::InvalidInput),
    ] {
        let err = note
            .move_note(
                MoveInput {
                    id: target_id.clone(),
                    expected_revision: target_rev.clone(),
                    new_path: new_path.into(),
                    update_backlinks: false,
                },
                &ai_ctx(None),
            )
            .unwrap_err();
        assert_eq!(err.code, expected_code, "path {new_path}");
    }
    let stale = note
        .move_note(
            MoveInput {
                id: target_id.clone(),
                expected_revision: "blake3:stale".into(),
                new_path: "folder/new/other.md".into(),
                update_backlinks: false,
            },
            &ai_ctx(None),
        )
        .unwrap_err();
    assert_eq!(stale.code, ErrorCode::RevisionConflict);
    assert_eq!(
        note.read_by_id(&target_id).unwrap().path,
        "folder/new/renamed.md"
    );

    // Moving without backlink updates is not transactional: source stays stale
    // and doctor reports the breakage.
    let source_before_noop = fs::read_to_string(env.vault.join("notes/source.md")).unwrap();
    let second_move = note
        .move_note(
            MoveInput {
                id: target_id.clone(),
                expected_revision: target_rev.clone(),
                new_path: "folder/new/final.md".into(),
                update_backlinks: false,
            },
            &ai_ctx(None),
        )
        .unwrap();
    assert!(second_move.backlinks.updated.is_empty());
    assert!(second_move.backlinks.failed.is_empty());
    assert_eq!(second_move.revision, target_rev);
    assert_eq!(
        fs::read_to_string(env.vault.join("notes/source.md")).unwrap(),
        source_before_noop
    );
    assert!(!env.vault.join("folder/new/renamed.md").exists());
    assert!(env.vault.join("folder/new/final.md").exists());
    let report = run_doctor(note, false).unwrap();
    assert!(report.summary.broken_links >= 5, "{:#?}", report.summary);
    assert_eq!(report.summary.missing_blocks, 0);
    assert!(report.summary.issues > 0);

    let missing = note
        .move_note(
            MoveInput {
                id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".into(),
                expected_revision: target_rev,
                new_path: "folder/new/missing.md".into(),
                update_backlinks: false,
            },
            &ai_ctx(None),
        )
        .unwrap_err();
    assert_eq!(missing.code, ErrorCode::NotFound);
}

#[cfg(windows)]
fn hold_without_write_or_delete_sharing(
    path: &std::path::Path,
) -> windows_sys::Win32::Foundation::HANDLE {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{GENERIC_READ, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, OPEN_EXISTING,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    assert_ne!(handle, INVALID_HANDLE_VALUE, "CreateFileW failed");
    handle
}

#[cfg(windows)]
#[test]
fn partial_backlink_failure_is_reported_without_rolling_back_the_move() {
    use windows_sys::Win32::Foundation::CloseHandle;

    let env = test_env("UTC");
    let note = &env.note;
    let target = note
        .create(
            verified_input("Partial Target", "target body", Some("folder/target.md")),
            Actor::Ai,
        )
        .unwrap();
    let target_id = target.note.id.clone();
    let target_rev = target.note.revision.clone();
    let source_a = note
        .create(
            verified_input(
                "Partial Source A",
                "[target](../folder/target.md)\n",
                Some("notes/source-a.md"),
            ),
            Actor::Ai,
        )
        .unwrap();
    let source_b = note
        .create(
            verified_input(
                "Partial Source B",
                "See [[Partial Target]].\n",
                Some("notes/source-b.md"),
            ),
            Actor::Ai,
        )
        .unwrap();
    let source_a_path = env.vault.join(&source_a.note.path);
    let source_b_path = env.vault.join(&source_b.note.path);
    let source_a_before = fs::read(&source_a_path).unwrap();
    let source_b_before = fs::read_to_string(&source_b_path).unwrap();

    // A real file-sharing lock on Windows makes the replace fail for this
    // source only; reading the note during reconcile still succeeds.
    let held_handle = hold_without_write_or_delete_sharing(&source_a_path);
    let result = note.move_note(
        MoveInput {
            id: target_id.clone(),
            expected_revision: target_rev.clone(),
            new_path: "folder/renamed.md".into(),
            update_backlinks: true,
        },
        &ai_ctx(None),
    );
    unsafe {
        CloseHandle(held_handle);
    }
    let result = result.unwrap();
    assert_eq!(result.new_path, "folder/renamed.md");
    assert_eq!(result.revision, target_rev);
    assert!(env.vault.join("folder/renamed.md").exists());
    assert!(!env.vault.join("folder/target.md").exists());
    assert_eq!(result.backlinks.updated, vec!["notes/source-b.md"]);
    assert_eq!(result.backlinks.failed.len(), 1);
    assert_eq!(result.backlinks.failed[0].path, "notes/source-a.md");
    assert_eq!(result.backlinks.failed[0].error_code, "INTERNAL");
    assert!(!result.backlinks.failed[0].message.is_empty());

    // The successfully updated source is committed; the failed one is untouched;
    // moving the note file is not rolled back.
    assert_eq!(fs::read(&source_a_path).unwrap(), source_a_before);
    let source_b_after = fs::read_to_string(&source_b_path).unwrap();
    assert_ne!(source_b_after, source_b_before);
    assert!(source_b_after.contains("[[renamed]]"));
    assert_eq!(
        note.read_by_id(&target_id).unwrap().path,
        "folder/renamed.md"
    );
    let report = run_doctor(note, false).unwrap();
    assert!(report.summary.broken_links >= 1);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue.kind == "broken_link")
    );
}

#[test]
fn doctor_reports_relative_attachments_invalidated_by_move_and_ignores_non_local_refs() {
    let env = test_env("UTC");
    let note = &env.note;
    fs::create_dir_all(env.vault.join("assets")).unwrap();
    fs::write(
        env.vault.join("assets/pic.png"),
        b"fixture attachment bytes",
    )
    .unwrap();
    let body = concat!(
        "See ![pic](../assets/pic.png) and [diagram](../assets/pic.png).\n",
        "Remote ![remote](https://example.invalid/pic.png) is ignored.\n",
        "Inline `![code](../assets/missing-inline.png)` is ignored.\n",
        "```md\n![fenced](../assets/missing-fenced.png)\n```\n",
    );
    let target = note
        .create(
            verified_input("Attachment Note", body, Some("notes/attachment-note.md")),
            Actor::Ai,
        )
        .unwrap();
    let before = run_doctor(note, false).unwrap();
    assert_eq!(before.summary.broken_attachments, 0);

    note.move_note(
        MoveInput {
            id: target.note.id.clone(),
            expected_revision: target.note.revision.clone(),
            new_path: "archive/deep/attachment-note.md".into(),
            update_backlinks: false,
        },
        &ai_ctx(None),
    )
    .unwrap();
    let after = run_doctor(note, false).unwrap();
    assert_eq!(after.summary.broken_attachments, 2);
    let attachment_issues: Vec<_> = after
        .issues
        .iter()
        .filter(|issue| issue.kind == "broken_attachment")
        .collect();
    assert_eq!(attachment_issues.len(), 2);
    assert!(
        attachment_issues
            .iter()
            .all(|issue| issue.path.as_deref() == Some("archive/deep/attachment-note.md"))
    );
    assert_eq!(
        attachment_issues
            .iter()
            .filter(|issue| issue.message.contains("../assets/pic.png"))
            .count(),
        2
    );
    assert!(env.vault.join("assets/pic.png").exists());
    assert!(!env.vault.join("archive/assets/pic.png").exists());
}

#[test]
fn direct_delete_is_durable_idempotent_and_never_creates_trash_or_recovery() {
    let env = test_env("UTC");
    let note = &env.note;
    let created = note
        .create(
            CreateInput {
                title: "Delete Me".into(),
                body: "delete secret body token".into(),
                verified: true,
                ..CreateInput::default()
            },
            Actor::Ai,
        )
        .unwrap();
    let id = created.note.id.clone();
    let rev = created.note.revision.clone();
    let path = env.vault.join(&created.note.path);

    let conflict = note
        .delete(&id, "blake3:wrong", "key-wrong", &ai_ctx(None))
        .unwrap_err();
    assert_eq!(conflict.code, ErrorCode::RevisionConflict);
    assert!(path.exists());

    let deleted = note
        .delete(&id, &rev, "delete-key-1", &ai_ctx(None))
        .unwrap();
    assert_eq!(deleted.id, id);
    assert!(deleted.deleted);
    assert!(!deleted.already_deleted);
    assert_eq!(deleted.revision_before, rev);
    assert!(!path.exists());
    assert!(!env.vault.join(".note/trash").exists());
    assert!(!env.vault.join(".note/trash").exists());
    let missing = note.read_by_id(&id).unwrap_err();
    assert_eq!(missing.code, ErrorCode::NotFound);
    let search = note
        .search(&SearchInput {
            query: "delete secret body token".into(),
            include_untrusted: true,
            ..SearchInput::default()
        })
        .unwrap();
    assert!(search.results.is_empty());
    let graph = note.graph().unwrap();
    assert!(
        !graph
            .nodes
            .iter()
            .any(|node| node.id.as_deref() == Some(id.as_str()))
    );
    let status = note.index_status().unwrap();
    assert_eq!(status.documents, 0);

    // Same idempotency key and id returns success even after the file is gone.
    let retried = note
        .delete(&id, &rev, "delete-key-1", &ai_ctx(None))
        .unwrap();
    assert!(retried.deleted);
    assert!(retried.already_deleted);
    assert_eq!(retried.revision_before, rev);
    let log = fs::read_to_string(env.vault.join(".note/idempotency/deletes.json")).unwrap();
    assert!(log.contains("delete-key-1"));
    assert!(!log.contains("delete secret body token"));
    assert!(!env.vault.join(".note/trash").exists());

    // Reusing the key for a different note is rejected.
    let other = note
        .create(basic_create_input("Other Delete", "other body"), Actor::Ai)
        .unwrap();
    let reused = note
        .delete(
            &other.note.id,
            &other.note.revision,
            "delete-key-1",
            &ai_ctx(None),
        )
        .unwrap_err();
    assert_eq!(reused.code, ErrorCode::InvalidInput);
    assert!(env.vault.join(&other.note.path).exists());

    // Empty idempotency key is invalid.
    let empty_key = note
        .delete(&other.note.id, &other.note.revision, "  ", &ai_ctx(None))
        .unwrap_err();
    assert_eq!(empty_key.code, ErrorCode::InvalidInput);
}

#[test]
fn delete_honors_task_leases_but_human_delete_can_invalidate_them() {
    let env = test_env("UTC");
    let note = &env.note;
    let created = note
        .create(
            verified_input("Leased Delete", "leased delete body", None),
            Actor::Ai,
        )
        .unwrap();
    let id = created.note.id.clone();
    let rev = created.note.revision.clone();
    let grant = note.lease_acquire(&id, Some(60)).unwrap();

    let held = note
        .delete(&id, &rev, "lease-delete-key", &ai_ctx(None))
        .unwrap_err();
    assert_eq!(held.code, ErrorCode::LeaseHeld);
    assert!(held.expires_at.is_some());
    assert!(env.vault.join(&created.note.path).exists());

    let lost = note
        .delete(
            &id,
            &rev,
            "lease-delete-key",
            &ai_ctx(Some("note-lease-1-wrong".into())),
        )
        .unwrap_err();
    assert_eq!(lost.code, ErrorCode::LeaseLost);

    let deleted = note
        .delete(
            &id,
            &rev,
            "lease-delete-key",
            &ai_ctx(Some(grant.token.clone())),
        )
        .unwrap();
    assert!(deleted.deleted);
    assert!(!env.vault.join(&created.note.path).exists());
    assert!(note.lease_status(&id).unwrap().is_none());

    // A human delete needs no lease token and invalidates any active lease.
    let human_note = note
        .create(
            verified_input("Human Leased Delete", "human leased body", None),
            Actor::Ai,
        )
        .unwrap();
    let human_id = human_note.note.id.clone();
    let human_rev = human_note.note.revision.clone();
    let human_grant = note.lease_acquire(&human_id, Some(60)).unwrap();
    let human_deleted = note
        .delete(
            &human_id,
            &human_rev,
            "human-delete-key",
            &WriteContext::human(),
        )
        .unwrap();
    assert!(human_deleted.deleted);
    assert!(note.lease_status(&human_id).unwrap().is_none());
    assert!(!env.vault.join(&human_note.note.path).exists());
    let old_token_write = note
        .update(
            &human_id,
            &human_rev,
            UpdateInput {
                title: Some("after delete".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(Some(human_grant.token)),
        )
        .unwrap_err();
    assert_eq!(old_token_write.code, ErrorCode::NotFound);

    // Archive keeps the file; direct delete removes it.
    let archived = note
        .create(
            verified_input("Archived Delete", "archived body", None),
            Actor::Ai,
        )
        .unwrap();
    let archived_id = archived.note.id.clone();
    let archived_rev = archived.note.revision.clone();
    let archived_update = note
        .update(
            &archived_id,
            &archived_rev,
            UpdateInput {
                status: Some(note_core::model::NoteStatus::Archived),
                ..UpdateInput::default()
            },
            &ai_ctx(None),
        )
        .unwrap();
    assert!(env.vault.join(&archived_update.path).exists());
    note.delete(
        &archived_id,
        &archived_update.revision,
        "archived-delete-key",
        &ai_ctx(None),
    )
    .unwrap();
    assert!(!env.vault.join(&archived_update.path).exists());
}

#[test]
fn lease_lifecycle_ttl_fencing_takeover_and_human_writes_are_enforced() {
    let env = test_env("UTC");
    let note = &env.note;
    let created = note
        .create(basic_create_input("Lease Note", "lease body v1"), Actor::Ai)
        .unwrap();
    let id = created.note.id.clone();
    let mut rev = created.note.revision.clone();

    let grant1 = note.lease_acquire(&id, Some(60)).unwrap();
    assert_eq!(grant1.id, id);
    assert_eq!(grant1.fencing, 1);
    assert_eq!(grant1.ttl_seconds, 60);
    assert_eq!(format_utc(grant1.expires_at), "2026-12-17T10:01:00Z");
    assert!(grant1.token.starts_with("note-lease-1-"));

    // note_read exposes only an active lease summary, never the token.
    let read = note.read_by_id(&id).unwrap();
    let summary = read.lease.as_ref().expect("lease summary");
    assert_eq!(summary.fencing, 1);
    assert_eq!(summary.holder, "ai");
    let read_json = serde_json::to_string(&read).unwrap();
    assert!(
        !read_json.contains(&grant1.token),
        "lease token leaked into note_read"
    );
    assert!(read_json.contains("\"lease\""));

    let held = note.lease_acquire(&id, Some(60)).unwrap_err();
    assert_eq!(held.code, ErrorCode::LeaseHeld);
    assert_eq!(held.expires_at.as_deref(), Some("2026-12-17T10:01:00Z"));
    let held_write = note
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("blocked".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(None),
        )
        .unwrap_err();
    assert_eq!(held_write.code, ErrorCode::LeaseHeld);
    let wrong_token = note
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("blocked".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(Some("note-lease-0-wrong".into())),
        )
        .unwrap_err();
    assert_eq!(wrong_token.code, ErrorCode::LeaseLost);

    let with_token = note
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("lease body v2".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(Some(grant1.token.clone())),
        )
        .unwrap();
    assert_eq!(with_token.lease.as_ref().unwrap().fencing, 1);
    rev = with_token.revision.clone();

    // Renew extends TTL using the current token; a second acquisition still fails.
    env.clock.set("2026-12-17T10:00:20Z");
    let renewed = note.lease_renew(&id, &grant1.token, None).unwrap();
    assert_eq!(renewed.fencing, 1);
    assert_eq!(renewed.token, grant1.token);
    assert_eq!(format_utc(renewed.expires_at), "2026-12-17T10:01:20Z");
    assert_eq!(
        note.lease_acquire(&id, None).unwrap_err().code,
        ErrorCode::LeaseHeld
    );

    // After TTL expiry, old tokens are lost and no longer block writes without a token.
    env.clock.set("2026-12-17T10:01:21Z");
    assert!(note.lease_status(&id).unwrap().is_none());
    let renew_expired = note.lease_renew(&id, &grant1.token, None).unwrap_err();
    assert_eq!(renew_expired.code, ErrorCode::LeaseLost);
    let release_expired = note.lease_release(&id, &grant1.token).unwrap_err();
    assert_eq!(release_expired.code, ErrorCode::LeaseLost);
    let old_token_write = note
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("stale token attempt".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(Some(grant1.token.clone())),
        )
        .unwrap_err();
    assert_eq!(
        old_token_write.code,
        ErrorCode::LeaseLost,
        "old token rejected even with matching revision"
    );
    let no_token_after_expiry = note
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("lease body v3".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(None),
        )
        .unwrap();
    rev = no_token_after_expiry.revision.clone();
    assert!(no_token_after_expiry.lease.is_none());

    // Fencing increases; old token still loses against a new lease.
    let grant2 = note.lease_acquire(&id, Some(120)).unwrap();
    assert_eq!(grant2.fencing, 2);
    assert!(grant2.token.starts_with("note-lease-2-"));
    let old_fencing = note
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("old fencing".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(Some(grant1.token.clone())),
        )
        .unwrap_err();
    assert_eq!(old_fencing.code, ErrorCode::LeaseLost);

    // Explicit human takeover invalidates the active lease.
    let takeover = note.lease_takeover(&id).unwrap();
    assert!(takeover.invalidated);
    assert!(note.lease_status(&id).unwrap().is_none());
    let taken_over = note
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("after takeover".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(Some(grant2.token.clone())),
        )
        .unwrap_err();
    assert_eq!(taken_over.code, ErrorCode::LeaseLost);
    assert!(!note.lease_takeover(&id).unwrap().invalidated);

    // AI move preserves the lease; human move invalidates it.
    let grant3 = note.lease_acquire(&id, Some(300)).unwrap();
    assert_eq!(grant3.fencing, 3);
    let ai_move = note
        .move_note(
            MoveInput {
                id: id.clone(),
                expected_revision: rev.clone(),
                new_path: "notes/lease-moved.md".into(),
                update_backlinks: true,
            },
            &ai_ctx(Some(grant3.token.clone())),
        )
        .unwrap();
    assert_eq!(ai_move.revision, rev);
    assert_eq!(note.lease_status(&id).unwrap().unwrap().fencing, 3);
    let human_move = note
        .move_note(
            MoveInput {
                id: id.clone(),
                expected_revision: rev.clone(),
                new_path: "notes/lease-moved-human.md".into(),
                update_backlinks: true,
            },
            &WriteContext::human(),
        )
        .unwrap();
    assert_eq!(human_move.revision, rev);
    assert!(note.lease_status(&id).unwrap().is_none());
    assert_eq!(
        note.update(
            &id,
            &rev,
            UpdateInput {
                title: Some("after human move".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(Some(grant3.token.clone())),
        )
        .unwrap_err()
        .code,
        ErrorCode::LeaseLost
    );

    // Release requires the live token; releasing twice or renewing after release fails.
    let grant4 = note.lease_acquire(&id, Some(30)).unwrap();
    assert_eq!(grant4.fencing, 4);
    let wrong_release = note.lease_release(&id, "note-lease-4-wrong").unwrap_err();
    assert_eq!(wrong_release.code, ErrorCode::LeaseLost);
    let released = note.lease_release(&id, &grant4.token).unwrap();
    assert!(released.released);
    assert_eq!(released.fencing, 4);
    assert_eq!(
        note.lease_release(&id, &grant4.token).unwrap_err().code,
        ErrorCode::LeaseLost
    );
    assert_eq!(
        note.lease_renew(&id, &grant4.token, None).unwrap_err().code,
        ErrorCode::LeaseLost
    );
    let after_release = note
        .update(
            &id,
            &rev,
            UpdateInput {
                title: Some("after release".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(Some(grant4.token.clone())),
        )
        .unwrap_err();
    assert_eq!(after_release.code, ErrorCode::LeaseLost);

    // Human save with an active lease succeeds and immediately invalidates it.
    let grant5 = note.lease_acquire(&id, Some(30)).unwrap();
    assert_eq!(grant5.fencing, 5);
    let human_save = note
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("human body".into()),
                ..UpdateInput::default()
            },
            &WriteContext::human(),
        )
        .unwrap();
    assert!(human_save.lease.is_none());
    assert_eq!(human_save.trust.effective, TrustState::Untrusted);
    rev = human_save.revision.clone();
    assert!(note.lease_status(&id).unwrap().is_none());
    let after_human = note
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("AI attempt".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(Some(grant5.token.clone())),
        )
        .unwrap_err();
    assert_eq!(after_human.code, ErrorCode::LeaseLost);

    // Lease state lives outside the disposable cache.
    let grant6 = note.lease_acquire(&id, Some(30)).unwrap();
    assert_eq!(grant6.fencing, 6);
    let lease_file = env.vault.join(".note/leases").join(format!("{id}.json"));
    assert!(lease_file.exists());
    fs::remove_dir_all(&note.cache_dir).unwrap();
    assert_eq!(note.lease_status(&id).unwrap().unwrap().fencing, 6);
    note.lease_release(&id, &grant6.token).unwrap();

    // Acquiring a lease for a missing or malformed id fails cleanly.
    assert_eq!(
        note.lease_acquire("01ARZ3NDEKTSV4RRFFQ69G5FAV", Some(10))
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert_eq!(
        note.lease_acquire("not-a-ulid", Some(10)).unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(
        note.lease_acquire(&id, Some(0)).unwrap_err().code,
        ErrorCode::InvalidInput
    );
}

#[test]
fn pending_delete_recovery_rechecks_lease_and_callers_revision() {
    let env = test_env("UTC");
    let note = &env.note;
    let created = note
        .create(
            verified_input("Pending Delete", "pending delete body", None),
            Actor::Ai,
        )
        .unwrap();
    let id = created.note.id.clone();
    let rev = created.note.revision.clone();
    let note_file = env.vault.join(&created.note.path);

    // Simulate a crash after the pending delete record was persisted but before
    // the note file was unlinked. This is the durable state the recovery branch
    // is designed for.
    let log_dir = env.vault.join(".note/idempotency");
    fs::create_dir_all(&log_dir).unwrap();
    let log_path = log_dir.join("deletes.json");
    let pending = serde_json::json!({
        "entries": {
            "pending-delete-key": {
                "id": id,
                "expected_revision": rev,
                "path": created.note.path,
                "pending": true
            }
        }
    });
    fs::write(&log_path, serde_json::to_vec_pretty(&pending).unwrap()).unwrap();

    let grant = note.lease_acquire(&id, Some(60)).unwrap();
    // While the lease is still active, a recovery retry without a token must
    // not bypass the lease.
    let held = note
        .delete(&id, &rev, "pending-delete-key", &ai_ctx(None))
        .unwrap_err();
    assert_eq!(held.code, ErrorCode::LeaseHeld);
    assert!(note_file.exists());

    // A human takeover invalidates the old token even though the file/revision
    // was unchanged by the takeover itself.
    let takeover = note.lease_takeover(&id).unwrap();
    assert!(takeover.invalidated);
    let stale = note
        .delete(
            &id,
            &rev,
            "pending-delete-key",
            &ai_ctx(Some(grant.token.clone())),
        )
        .unwrap_err();
    assert_eq!(stale.code, ErrorCode::LeaseLost);
    assert!(note_file.exists());

    // No token after takeover is allowed to proceed only with the exact
    // caller revision; a wrong revision must conflict and leave the file.
    let wrong_rev = note
        .delete(
            &id,
            "00000000000000000000000000",
            "pending-delete-key",
            &ai_ctx(None),
        )
        .unwrap_err();
    assert_eq!(wrong_rev.code, ErrorCode::RevisionConflict);
    assert_eq!(wrong_rev.current_revision.as_deref(), Some(rev.as_str()));
    assert!(note_file.exists());

    let recovered = note
        .delete(&id, &rev, "pending-delete-key", &ai_ctx(None))
        .unwrap();
    assert!(recovered.deleted);
    assert!(!recovered.already_deleted);
    assert!(!note_file.exists());
    let log: serde_json::Value = serde_json::from_slice(&fs::read(&log_path).unwrap()).unwrap();
    assert_eq!(log["entries"]["pending-delete-key"]["pending"], false);
}

#[cfg(windows)]
#[test]
fn human_write_uses_fail_closed_revocation_marker_when_lease_file_is_locked() {
    use windows_sys::Win32::Foundation::CloseHandle;

    let env = test_env("UTC");
    let note = &env.note;
    let created = note
        .create(
            verified_input("Locked Lease", "initial body", None),
            Actor::Ai,
        )
        .unwrap();
    let id = created.note.id.clone();
    let rev = created.note.revision.clone();
    let grant = note.lease_acquire(&id, Some(60)).unwrap();
    let lease_file = env.vault.join(".note/leases").join(format!("{id}.json"));
    let handle = hold_without_write_or_delete_sharing(&lease_file);

    let human_saved = note
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("human edited body".into()),
                ..UpdateInput::default()
            },
            &WriteContext::human(),
        )
        .unwrap();
    assert!(
        human_saved
            .warnings
            .iter()
            .any(|warning| warning.contains("revocation marker")),
        "human save warnings: {:?}",
        human_saved.warnings
    );
    let revoked_marker = env.vault.join(".note/leases").join(format!("{id}.revoked"));
    assert!(revoked_marker.exists());
    assert_eq!(
        note.read_by_id(&id).unwrap().trust.effective,
        TrustState::Untrusted
    );
    assert!(note.lease_status(&id).unwrap().is_none());

    // The old token cannot write even with the human's fresh revision.
    let stale = note
        .update(
            &id,
            &human_saved.revision,
            UpdateInput {
                title: Some("AI overwrite".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(Some(grant.token.clone())),
        )
        .unwrap_err();
    assert_eq!(stale.code, ErrorCode::LeaseLost);
    assert_eq!(
        note.read_by_id(&id).unwrap().metadata.unwrap().title,
        "Locked Lease"
    );
    assert_eq!(note.read_by_id(&id).unwrap().body, "human edited body");

    unsafe {
        CloseHandle(handle);
    }
    let next = note.lease_acquire(&id, Some(60)).unwrap();
    assert_eq!(next.fencing, grant.fencing + 1);
    assert!(!revoked_marker.exists());
    let old = note
        .update(
            &id,
            &human_saved.revision,
            UpdateInput {
                title: Some("Old token".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(Some(grant.token.clone())),
        )
        .unwrap_err();
    assert_eq!(old.code, ErrorCode::LeaseLost);
    note.lease_release(&id, &next.token).unwrap();
}

#[cfg(unix)]
#[test]
fn lease_status_reports_non_directory_leases_path_instead_of_no_lease() {
    let env = test_env("UTC");
    let note = &env.note;
    let created = note
        .create(
            basic_create_input("Broken lease directory", "body"),
            Actor::Ai,
        )
        .unwrap();
    let id = created.note.id;
    fs::write(env.vault.join(".note").join("leases"), b"not a directory").unwrap();
    let error = note.lease_status(&id).unwrap_err();
    assert_eq!(error.code, ErrorCode::Internal);
}
