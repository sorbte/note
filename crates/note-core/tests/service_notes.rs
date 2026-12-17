mod common;

use chrono::{Duration, NaiveDate};
use common::{basic_create_input, test_env};
use note_core::config::ReviewPolicy;
use note_core::model::{
    Actor, CreateInput, FreshnessStatus, InactiveReason, NoteKind, NoteStatus, Patch, TrustInput,
    TrustState, UpdateInput, VerifyInput, WriteContext, body_digest,
};
use note_core::search::SearchInput as CoreSearchInput;
use note_core::{ErrorCode, NoteService};

fn ai_ctx() -> WriteContext {
    WriteContext::ai(None)
}

fn latest_revision(note: &NoteService, id: &str) -> String {
    note.read_by_id(id).unwrap().revision
}

fn trust_ai(note: &NoteService, id: &str) -> note_core::service::NoteView {
    let revision = latest_revision(note, id);
    note.trust(
        id,
        &revision,
        TrustInput {
            trusted: true,
            basis: Some("checked against sources".into()),
        },
        &ai_ctx(),
    )
    .unwrap()
}

fn create_verified(
    note: &NoteService,
    title: &str,
    body: &str,
) -> note_core::service::CreateResult {
    note.create(
        CreateInput {
            title: title.into(),
            body: body.into(),
            verified: true,
            verification_basis: Some("test fixture basis".into()),
            ..CreateInput::default()
        },
        Actor::Ai,
    )
    .unwrap()
}

fn search(
    note: &NoteService,
    query: &str,
    include_untrusted: bool,
) -> note_core::search::SearchOutput {
    note.search(&CoreSearchInput {
        query: query.into(),
        include_untrusted,
        ..CoreSearchInput::default()
    })
    .unwrap()
}

#[test]
fn new_notes_are_unverified_and_untrusted_then_trust_review_and_body_edits_interact() {
    let env = test_env("UTC");
    let note = &env.note;
    let created = note
        .create(
            basic_create_input("Alpha Note", "unique-alpha original body"),
            Actor::Ai,
        )
        .unwrap();
    assert!(created.created);
    assert!(!created.idempotent_replay);
    assert_eq!(created.note.metadata.verified_at, None);
    assert_eq!(created.note.metadata.verified_by, None);
    assert_eq!(created.note.metadata.trust, TrustState::Untrusted);
    assert_eq!(created.note.trust.effective, TrustState::Untrusted);
    assert_eq!(created.note.freshness, FreshnessStatus::Unverified);
    assert!(!created.note.index_deferred);
    let id = created.note.id.clone();
    let rev0 = created.note.revision.clone();

    let read = note.read_by_id(&id).unwrap();
    assert_eq!(read.revision, rev0);
    assert_eq!(read.body, "unique-alpha original body");
    assert!(read.raw.contains("title: Alpha Note"));
    assert!(read.warnings.iter().any(|w| w.contains("UNVERIFIED")));
    assert!(read.warnings.iter().any(|w| w.contains("UNTRUSTED")));
    assert!(read.lease.is_none());

    let before = search(note, "unique-alpha", false);
    assert!(before.results.is_empty());
    assert_eq!(before.omitted_untrusted, 1);
    assert_eq!(before.total_matches, 0);

    let included = search(note, "unique-alpha", true);
    assert_eq!(included.results.len(), 1);
    assert_eq!(included.results[0].trust.effective, TrustState::Untrusted);
    assert_eq!(included.results[0].freshness, FreshnessStatus::Unverified);
    assert_eq!(included.omitted_untrusted, 0);
    assert!(
        included.results[0]
            .warnings
            .iter()
            .any(|w| w.contains("untrusted"))
    );
    assert!(
        included.results[0]
            .warnings
            .iter()
            .any(|w| w.contains("unverified"))
    );

    // Trust promotion requires a non-empty basis and records the AI actor/digest.
    let missing_basis = note
        .trust(
            &id,
            &rev0,
            TrustInput {
                trusted: true,
                basis: Some("   ".into()),
            },
            &ai_ctx(),
        )
        .unwrap_err();
    assert_eq!(missing_basis.code, ErrorCode::InvalidInput);

    let trusted = note
        .trust(
            &id,
            &rev0,
            TrustInput {
                trusted: true,
                basis: Some(" checked against sources ".into()),
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(trusted.trust.effective, TrustState::Trusted);
    assert_eq!(trusted.trust.reviewed_by, Some(Actor::Ai));
    assert_eq!(
        trusted.trust.review_basis.as_deref(),
        Some("checked against sources")
    );
    assert_eq!(
        trusted.trust.body_digest,
        Some(body_digest("unique-alpha original body"))
    );
    // Trust and freshness are independent: still unverified.
    assert_eq!(trusted.freshness, FreshnessStatus::Unverified);
    assert_eq!(trusted.metadata.verified_at, None);
    let rev1 = trusted.revision.clone();
    assert_ne!(rev1, rev0);

    let hit = search(note, "unique-alpha", false);
    assert_eq!(hit.results.len(), 1);
    assert_eq!(hit.results[0].trust.effective, TrustState::Trusted);
    assert_eq!(hit.results[0].freshness, FreshnessStatus::Unverified);
    assert!(
        hit.results[0]
            .warnings
            .iter()
            .any(|w| w.contains("TRUST REVIEWED BY AI"))
    );
    assert_eq!(hit.omitted_untrusted, 0);

    // Metadata-only update leaves trust review intact.
    let metadata_update = note
        .update(
            &id,
            &rev1,
            UpdateInput {
                tags: Some(vec!["New".into(), "new".into()]),
                summary: Some("summary text".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(metadata_update.trust.effective, TrustState::Trusted);
    assert_eq!(metadata_update.metadata.tags, vec!["new"]);
    assert_eq!(metadata_update.freshness, FreshnessStatus::Unverified);
    let rev2 = metadata_update.revision.clone();

    // Body update through note invalidates and clears trust fields immediately.
    env.clock.set("2026-12-17T10:05:00Z");
    let body_update = note
        .update(
            &id,
            &rev2,
            UpdateInput {
                append: Some("appended paragraph".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(body_update.trust.effective, TrustState::Untrusted);
    assert_eq!(body_update.trust.declared, TrustState::Untrusted);
    assert_eq!(body_update.trust.reviewed_by, None);
    assert_eq!(body_update.metadata.trust_reviewed_at, None);
    assert_eq!(body_update.metadata.trust_body_digest, None);
    assert_eq!(body_update.trust.invalid_reason, None);
    let rev3 = body_update.revision.clone();
    assert_ne!(rev3, rev2);
    let read = note.read_by_id(&id).unwrap();
    assert_eq!(
        read.body,
        "unique-alpha original body\n\nappended paragraph"
    );
    let after = search(note, "unique-alpha", false);
    assert_eq!(after.results.len(), 0);
    assert_eq!(after.omitted_untrusted, 1);
    let included = search(note, "unique-alpha", true);
    assert_eq!(included.results[0].trust.effective, TrustState::Untrusted);
    assert_eq!(included.results[0].trust.declared, TrustState::Untrusted);

    // Re-review restores default search; then AI verification records actor/basis.
    let retrusted = trust_ai(note, &id);
    let rev4 = retrusted.revision.clone();
    env.clock.set("2026-12-17T10:10:00Z");
    let verified = note
        .verify(
            &id,
            &rev4,
            VerifyInput {
                verification_basis: Some("  exercised locally  ".into()),
                ..VerifyInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(
        verified.metadata.verified_at,
        Some(NaiveDate::from_ymd_opt(2026, 12, 17).unwrap())
    );
    assert_eq!(verified.metadata.verified_by, Some(Actor::Ai));
    assert_eq!(
        verified.metadata.verification_basis.as_deref(),
        Some("exercised locally")
    );
    assert_eq!(
        verified.metadata.review_after,
        Some(NaiveDate::from_ymd_opt(2027, 6, 15).unwrap()),
        "default normal review policy is 180 days"
    );
    assert_eq!(verified.freshness, FreshnessStatus::Fresh);
    assert_eq!(
        verified.trust.effective,
        TrustState::Trusted,
        "verify must not alter trust"
    );
    assert!(verified.metadata.updated_at > retrusted.metadata.updated_at);
    let rev5 = verified.revision.clone();

    let read = note.read_by_id(&id).unwrap();
    assert!(read.warnings.iter().any(|w| w.contains("VERIFIED BY AI")));
    assert!(
        read.warnings
            .iter()
            .any(|w| w.contains("TRUST REVIEWED BY AI"))
    );
    let hit = search(note, "unique-alpha", false);
    assert_eq!(hit.results.len(), 1);
    assert_eq!(hit.results[0].freshness, FreshnessStatus::Fresh);
    assert!(
        hit.results[0]
            .warnings
            .iter()
            .any(|w| w.contains("VERIFIED BY AI"))
    );

    // A human write records actor=human and invalidates a lease (none here).
    let human_verified = note
        .verify(
            &id,
            &rev5,
            VerifyInput {
                verification_basis: Some("human checked the result".into()),
                review_policy: Some(ReviewPolicy::None),
                ..VerifyInput::default()
            },
            &WriteContext::human(),
        )
        .unwrap();
    assert_eq!(human_verified.metadata.verified_by, Some(Actor::Human));
    assert_eq!(human_verified.metadata.review_after, None);
    assert!(
        note.read_by_id(&id)
            .unwrap()
            .warnings
            .iter()
            .any(|w| w.contains("VERIFIED BY HUMAN"))
    );
    // Empty-trust revocation clears review records.
    let revoked = note
        .trust(
            &id,
            &human_verified.revision,
            TrustInput {
                trusted: false,
                basis: Some("ignored".into()),
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(revoked.trust.effective, TrustState::Untrusted);
    assert_eq!(revoked.metadata.trust_reviewed_by, None);
    assert_eq!(revoked.metadata.trust_review_basis, None);
    assert_eq!(revoked.metadata.trust_body_digest, None);
}

#[test]
fn review_policy_and_expiry_verify_rules_are_enforced() {
    let env = test_env("UTC");
    let note = &env.note;
    let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();

    let fast = note
        .create(
            CreateInput {
                title: "Fast policy".into(),
                body: "fast body".into(),
                verified: true,
                verification_basis: Some("basis".into()),
                review_policy: Some(ReviewPolicy::Fast),
                ..CreateInput::default()
            },
            Actor::Ai,
        )
        .unwrap();
    assert_eq!(fast.note.metadata.verified_at, Some(today));
    assert_eq!(fast.note.metadata.verified_by, Some(Actor::Ai));
    assert_eq!(
        fast.note.metadata.review_after,
        Some(today + Duration::days(90))
    );
    assert_eq!(fast.note.freshness, FreshnessStatus::Fresh);

    let none = note
        .create(
            CreateInput {
                title: "No review schedule".into(),
                body: "none body".into(),
                verified: true,
                review_policy: Some(ReviewPolicy::None),
                ..CreateInput::default()
            },
            Actor::Ai,
        )
        .unwrap();
    assert_eq!(none.note.metadata.verified_at, Some(today));
    assert_eq!(none.note.metadata.review_after, None);

    let both_error = note
        .create(
            CreateInput {
                title: "Bad".into(),
                body: "bad".into(),
                verified: true,
                review_policy: Some(ReviewPolicy::Fast),
                review_after: Some(today),
                ..CreateInput::default()
            },
            Actor::Ai,
        )
        .unwrap_err();
    assert_eq!(both_error.code, ErrorCode::InvalidInput);

    for input in [
        CreateInput {
            title: "Unverified with policy".into(),
            body: "x".into(),
            review_policy: Some(ReviewPolicy::Fast),
            ..CreateInput::default()
        },
        CreateInput {
            title: "Unverified with expiry".into(),
            body: "x".into(),
            expires_at: Some(today),
            ..CreateInput::default()
        },
        CreateInput {
            title: "Unverified with basis".into(),
            body: "x".into(),
            verification_basis: Some("basis".into()),
            ..CreateInput::default()
        },
    ] {
        let err = note.create(input, Actor::Ai).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidInput);
    }

    // Expiry semantics with an expired note.
    let expiring = note
        .create(
            CreateInput {
                title: "Expiring note".into(),
                body: "expires tomorrow boundary".into(),
                verified: true,
                expires_at: Some(today),
                ..CreateInput::default()
            },
            Actor::Ai,
        )
        .unwrap();
    assert_eq!(expiring.note.freshness, FreshnessStatus::Fresh);
    let id = expiring.note.id.clone();
    let rev = expiring.note.revision.clone();
    env.clock.set("2026-12-18T10:00:00Z");
    let read = note.read_by_id(&id).unwrap();
    assert_eq!(read.freshness, FreshnessStatus::Expired);
    assert!(read.warnings.iter().any(|w| w.contains("EXPIRED")));

    let err = note
        .verify(
            &id,
            &rev,
            VerifyInput {
                verification_basis: Some("rechecked".into()),
                ..VerifyInput::default()
            },
            &ai_ctx(),
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    let still_same_day = note
        .verify(
            &id,
            &rev,
            VerifyInput {
                verification_basis: Some("rechecked".into()),
                expires_at: Patch::Value(NaiveDate::from_ymd_opt(2026, 12, 18).unwrap()),
                ..VerifyInput::default()
            },
            &ai_ctx(),
        )
        .unwrap_err();
    assert_eq!(still_same_day.code, ErrorCode::InvalidInput);

    let reviewed = note
        .verify(
            &id,
            &rev,
            VerifyInput {
                verification_basis: Some("rechecked on 12-18".into()),
                review_policy: None,
                review_after: Patch::Null,
                expires_at: Patch::Value(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()),
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(
        reviewed.metadata.verified_at,
        Some(NaiveDate::from_ymd_opt(2026, 12, 18).unwrap())
    );
    assert_eq!(reviewed.metadata.review_after, None);
    assert_eq!(
        reviewed.metadata.expires_at,
        Some(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap())
    );
    assert_eq!(reviewed.freshness, FreshnessStatus::Fresh);
    let rev2 = reviewed.revision.clone();

    // Explicit policy computes a new absolute date; expiry remains unchanged.
    let policy_verified = note
        .verify(
            &id,
            &rev2,
            VerifyInput {
                verification_basis: Some("normal policy".into()),
                review_policy: Some(ReviewPolicy::Normal),
                ..VerifyInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(
        policy_verified.metadata.review_after,
        Some(NaiveDate::from_ymd_opt(2026, 12, 18).unwrap() + Duration::days(180))
    );
    assert_eq!(
        policy_verified.metadata.expires_at,
        Some(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap())
    );

    // Mutual exclusion on verify.
    let both_error = note
        .verify(
            &id,
            &policy_verified.revision,
            VerifyInput {
                review_policy: Some(ReviewPolicy::Fast),
                review_after: Patch::Value(today),
                ..VerifyInput::default()
            },
            &ai_ctx(),
        )
        .unwrap_err();
    assert_eq!(both_error.code, ErrorCode::InvalidInput);

    // Update can explicitly clear review_after and expires_at.
    let cleared = note
        .update(
            &id,
            &policy_verified.revision,
            UpdateInput {
                review_after: Patch::Null,
                expires_at: Patch::Null,
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(cleared.metadata.review_after, None);
    assert_eq!(cleared.metadata.expires_at, None);
    assert_eq!(
        cleared.metadata.verified_at,
        Some(NaiveDate::from_ymd_opt(2026, 12, 18).unwrap())
    );
    assert_eq!(cleared.freshness, FreshnessStatus::Fresh);
}

#[test]
fn update_checks_revision_preserves_unknown_fields_and_crlf_and_appends_at_block_boundary() {
    let env = test_env("UTC");
    let note = &env.note;
    let created = note
        .create(basic_create_input("CRLF Note", "第一段"), Actor::Ai)
        .unwrap();
    let id = created.note.id.clone();
    let old_rev = created.note.revision.clone();
    let path = env.vault.join(&created.note.path);

    // Simulate an existing CRLF file carrying an unknown frontmatter field.
    let raw = std::fs::read_to_string(&path).unwrap();
    let lf = raw.replace("\r\n", "\n");
    let closing = lf[4..]
        .find("\n---\n")
        .expect("closing frontmatter delimiter")
        + 4;
    let injected = format!(
        "{}\ncustom_field: keep-me\nextra: [one, two]{}",
        &lf[..closing],
        &lf[closing..]
    );
    assert!(injected.contains("custom_field: keep-me"));
    let crlf = injected.replace('\n', "\r\n");
    std::fs::write(&path, &crlf).unwrap();
    let before = note.read_by_id(&id).unwrap();
    assert_ne!(before.revision, old_rev);
    let rev = before.revision.clone();

    let stale = note
        .update(
            &id,
            &old_rev,
            UpdateInput {
                title: Some("Nope".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap_err();
    assert_eq!(stale.code, ErrorCode::RevisionConflict);
    assert_eq!(stale.current_revision.as_deref(), Some(rev.as_str()));
    assert_eq!(note.read_by_id(&id).unwrap().revision, rev);

    let both = note
        .update(
            &id,
            &rev,
            UpdateInput {
                body: Some("x".into()),
                append: Some("y".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap_err();
    assert_eq!(both.code, ErrorCode::InvalidInput);
    let empty_title = note
        .update(
            &id,
            &rev,
            UpdateInput {
                title: Some("  ".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap_err();
    assert_eq!(empty_title.code, ErrorCode::InvalidInput);

    env.clock.set("2026-12-17T10:30:00Z");
    let updated = note
        .update(
            &id,
            &rev,
            UpdateInput {
                append: Some("第二段".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    let read = note.read_by_id(&id).unwrap();
    assert_eq!(read.body, "第一段\r\n\r\n第二段");
    assert!(read.raw.contains("custom_field: keep-me"));
    assert!(read.raw.contains("extra:"));
    assert!(read.raw.contains("第一段\r\n\r\n第二段"));
    assert!(!read.raw.contains("\n") || read.raw.matches("\r\n").count() > 0);
    // All newlines in managed serialization kept CRLF; ensure no lone LF.
    assert_eq!(read.raw.replace("\r\n", "").matches('\n').count(), 0);
    assert_eq!(
        updated
            .metadata
            .updated_at
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        "2026-12-17T10:30:00Z"
    );
    assert!(updated.metadata.created_at < updated.metadata.updated_at);

    // Whole-body replacement and trust invalidation on body change through update.
    let verified = note
        .verify(
            &id,
            &updated.revision,
            VerifyInput {
                verification_basis: Some("basis".into()),
                ..VerifyInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    let trusted = note
        .trust(
            &id,
            &verified.revision,
            TrustInput {
                trusted: true,
                basis: Some("reviewed".into()),
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(trusted.trust.effective, TrustState::Trusted);

    // Replacing with identical body bytes does not invalidate trust.
    let same_body = note
        .update(
            &id,
            &trusted.revision,
            UpdateInput {
                body: Some("第一段\r\n\r\n第二段".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(same_body.trust.effective, TrustState::Trusted);
    let replaced = note
        .update(
            &id,
            &same_body.revision,
            UpdateInput {
                body: Some("全新正文".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(replaced.trust.effective, TrustState::Untrusted);
    assert_eq!(note.read_by_id(&id).unwrap().body, "全新正文");
}

#[test]
fn superseded_replacement_validation_inactive_views_and_archive_are_not_delete() {
    let env = test_env("UTC");
    let note = &env.note;
    let a = create_verified(note, "Old approach", "old unique replacement topic");
    let a_id = a.note.id.clone();
    let b = create_verified(note, "New approach", "new unique replacement topic");
    let b_id = b.note.id.clone();

    let self_error = note
        .update(
            &a_id,
            &a.note.revision,
            UpdateInput {
                superseded_by: Patch::Value(a_id.clone()),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap_err();
    assert_eq!(self_error.code, ErrorCode::InvalidInput);
    let missing_error = note
        .update(
            &a_id,
            &a.note.revision,
            UpdateInput {
                superseded_by: Patch::Value("01ARZ3NDEKTSV4RRFFQ69G5FAV".into()),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap_err();
    assert_eq!(missing_error.code, ErrorCode::InvalidInput);

    let a_superseded = note
        .update(
            &a_id,
            &a.note.revision,
            UpdateInput {
                superseded_by: Patch::Value(b_id.clone()),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(a_superseded.freshness, FreshnessStatus::Inactive);
    assert_eq!(
        a_superseded.inactive_reason,
        Some(InactiveReason::Superseded)
    );
    assert_eq!(
        a_superseded.metadata.superseded_by.as_deref(),
        Some(b_id.as_str())
    );

    // Cycle A -> B -> A must be rejected when setting B.superseded_by=A.
    let cycle_error = note
        .update(
            &b_id,
            &b.note.revision,
            UpdateInput {
                superseded_by: Patch::Value(a_id.clone()),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap_err();
    assert_eq!(cycle_error.code, ErrorCode::InvalidInput);
    assert!(cycle_error.message.contains("cycle"));

    let read_a = note.read_by_id(&a_id).unwrap();
    assert_eq!(read_a.freshness, FreshnessStatus::Inactive);
    assert_eq!(read_a.superseded_by.as_deref(), Some(b_id.as_str()));
    assert!(read_a.warnings.iter().any(|w| w.contains("SUPERSEDED")));

    // A trusted superseded note is still omitted by default and counted.
    let a_trusted = trust_ai(note, &a_id);
    let b_trusted = trust_ai(note, &b_id);
    let default = search(note, "unique replacement", false);
    assert_eq!(default.results.len(), 1);
    assert_eq!(default.results[0].id.as_deref(), Some(b_id.as_str()));
    assert_eq!(default.omitted_inactive, 1);
    let inactive = note
        .search(&CoreSearchInput {
            query: "unique replacement".into(),
            include_inactive: true,
            ..CoreSearchInput::default()
        })
        .unwrap();
    assert_eq!(inactive.results.len(), 2);
    assert!(
        inactive
            .results
            .iter()
            .any(|hit| hit.id.as_deref() == Some(a_id.as_str())
                && hit.inactive_reason == Some(InactiveReason::Superseded))
    );

    // Archive is a status in the vault, not a delete. File remains and default search hides it.
    let archived = note
        .update(
            &b_id,
            &b_trusted.revision,
            UpdateInput {
                status: Some(NoteStatus::Archived),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(archived.freshness, FreshnessStatus::Inactive);
    assert_eq!(archived.inactive_reason, Some(InactiveReason::Archived));
    assert!(env.vault.join(&archived.path).exists());
    assert!(
        note.read_by_id(&b_id)
            .unwrap()
            .warnings
            .iter()
            .any(|w| w.contains("INACTIVE"))
    );
    let default = search(note, "unique replacement", false);
    assert_eq!(default.results.len(), 0);
    // Both notes are inactive now; omitted_inactive counts both.
    assert_eq!(default.omitted_inactive, 2);

    // Clearing superseded_by makes A active again; deprecated is also inactive.
    let active_a = note
        .update(
            &a_id,
            &a_trusted.revision,
            UpdateInput {
                superseded_by: Patch::Null,
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(active_a.freshness, FreshnessStatus::Fresh);
    assert_eq!(active_a.metadata.superseded_by, None);
    let deprecated = note
        .update(
            &a_id,
            &active_a.revision,
            UpdateInput {
                status: Some(NoteStatus::Deprecated),
                ..UpdateInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(deprecated.inactive_reason, Some(InactiveReason::Deprecated));
}

#[test]
fn create_idempotency_slug_collisions_and_path_validation() {
    let env = test_env("UTC");
    let note = &env.note;
    let input = CreateInput {
        idempotency_key: Some("create-key-1".into()),
        ..basic_create_input("Repeated Title", "idempotent body token")
    };
    let first = note.create(input.clone(), Actor::Ai).unwrap();
    assert!(first.created && !first.idempotent_replay);
    let second = note.create(input, Actor::Ai).unwrap();
    assert!(!second.created && second.idempotent_replay);
    assert_eq!(second.note.id, first.note.id);
    assert_eq!(second.note.path, first.note.path);
    assert_eq!(second.note.revision, first.note.revision);

    // Same title without a key doesn't collide on path and creates a new note.
    let third = note
        .create(
            basic_create_input("Repeated Title", "other body"),
            Actor::Ai,
        )
        .unwrap();
    assert!(third.created);
    assert_ne!(third.note.id, first.note.id);
    assert_eq!(third.note.path, "notes/repeated-title-2.md");
    assert_eq!(first.note.path, "notes/repeated-title.md");

    // Explicit target collision is reported, not overwritten.
    let collision = note
        .create(
            CreateInput {
                path: Some(first.note.path.clone()),
                ..basic_create_input("Collision", "must not overwrite")
            },
            Actor::Ai,
        )
        .unwrap_err();
    assert_eq!(collision.code, ErrorCode::TargetExists);
    assert_eq!(
        note.read_by_id(&first.note.id).unwrap().body,
        "idempotent body token"
    );

    let traversal = note
        .create(
            CreateInput {
                path: Some("../escape.md".into()),
                ..basic_create_input("Escape", "x")
            },
            Actor::Ai,
        )
        .unwrap_err();
    assert_eq!(traversal.code, ErrorCode::PathOutsideVault);
    let hidden = note
        .create(
            CreateInput {
                path: Some(".note/evil.md".into()),
                ..basic_create_input("Hidden", "x")
            },
            Actor::Ai,
        )
        .unwrap_err();
    assert_eq!(hidden.code, ErrorCode::PathOutsideVault);

    let empty_title = note
        .create(basic_create_input("   ", "x"), Actor::Ai)
        .unwrap_err();
    assert_eq!(empty_title.code, ErrorCode::InvalidInput);

    // Empty idempotency key is invalid rather than silently ignored.
    let empty_key = note
        .create(
            CreateInput {
                idempotency_key: Some("  ".into()),
                ..basic_create_input("Empty key", "x")
            },
            Actor::Ai,
        )
        .unwrap_err();
    assert_eq!(empty_key.code, ErrorCode::InvalidInput);

    // A note with an explicit custom path keeps kind/tags/sources and normalizes.
    let custom = note
        .create(
            CreateInput {
                title: "Custom note".into(),
                body: "custom body".into(),
                kind: Some(NoteKind::Project),
                tags: vec!["Project-X".into(), " project-x ".into()],
                aliases: vec![" Alias ".into()],
                applies_to: vec![" Rust 1.88 ".into()],
                sources: vec![" https://example.invalid/source ".into()],
                path: Some("projects/custom.md".into()),
                ..CreateInput::default()
            },
            Actor::Ai,
        )
        .unwrap();
    assert_eq!(custom.note.path, "projects/custom.md");
    assert_eq!(custom.note.metadata.kind, NoteKind::Project);
    assert_eq!(custom.note.metadata.tags, vec!["project-x"]);
    assert_eq!(custom.note.metadata.aliases, vec!["Alias"]);
    assert_eq!(custom.note.metadata.applies_to, vec!["Rust 1.88"]);
    assert_eq!(
        custom.note.metadata.sources,
        vec!["https://example.invalid/source"]
    );
    assert_eq!(custom.note.metadata.trust, TrustState::Untrusted);
}

#[test]
fn unmanaged_files_can_be_adopted_in_place_without_losing_original_text_then_reviewed() {
    let env = test_env("UTC");
    let note = &env.note;
    let plain_path = env.vault.join("notes/plain-import.md");
    let plain_text = "# Imported Plain\n\nKeep **this** text and [[other-note]].\n";
    std::fs::write(&plain_path, plain_text).unwrap();
    let plain_before = note.read_by_path("notes/plain-import.md").unwrap();
    assert!(plain_before.id.is_none());
    assert!(plain_before.metadata.is_none());
    assert_eq!(plain_before.body, plain_text);

    let adopted = note.adopt("notes/plain-import.md", None).unwrap();
    assert_eq!(adopted.path, "notes/plain-import.md");
    assert_eq!(adopted.title, "Imported Plain");
    assert_eq!(adopted.freshness, FreshnessStatus::Unverified);
    assert_eq!(adopted.trust.effective, TrustState::Untrusted);
    assert!(adopted.id.parse::<ulid::Ulid>().is_ok());
    let read = note.read_by_id(&adopted.id).unwrap();
    assert_eq!(read.body, plain_text);
    assert_eq!(read.revision, adopted.revision);

    // A file with malformed frontmatter keeps every original byte as body text;
    // adopting never guesses/discards unknown or unparsable content.
    let broken_text =
        "---\nschema: 4\nid: not-a-ulid\ntitle: [unterminated\n---\n\nBROKEN BODY keep-me\n";
    let broken_path = env.vault.join("notes/broken-import.md");
    std::fs::write(&broken_path, broken_text).unwrap();
    let malformed = note
        .adopt("notes/broken-import.md", Some("Imported Malformed"))
        .unwrap();
    assert_eq!(malformed.title, "Imported Malformed");
    let read = note.read_by_id(&malformed.id).unwrap();
    assert_eq!(read.body, broken_text);
    assert!(read.raw.contains("BROKEN BODY keep-me"));
    assert!(read.raw.contains("title: [unterminated"));

    // The new id participates in normal review operations once adopted.
    let verified = note
        .verify(
            &adopted.id,
            &adopted.revision,
            VerifyInput {
                verification_basis: Some("checked imported plain text".into()),
                ..VerifyInput::default()
            },
            &ai_ctx(),
        )
        .unwrap();
    assert_eq!(
        verified.metadata.verification_basis.as_deref(),
        Some("checked imported plain text")
    );
    trust_ai(note, &adopted.id);
    assert_eq!(
        note.read_by_id(&adopted.id).unwrap().trust.effective,
        TrustState::Trusted
    );

    let already = note.adopt("notes/plain-import.md", None).unwrap_err();
    assert_eq!(already.code, ErrorCode::InvalidInput);

    // Invalid UTF-8 is refused rather than lossily rewritten.
    let invalid_path = env.vault.join("notes/invalid-utf8.md");
    let invalid_bytes = [0xff, 0xfe, 0x00, 0x41];
    std::fs::write(&invalid_path, invalid_bytes).unwrap();
    let invalid = note.adopt("notes/invalid-utf8.md", None).unwrap_err();
    assert_eq!(invalid.code, ErrorCode::InvalidInput);
    assert_eq!(std::fs::read(&invalid_path).unwrap(), invalid_bytes);
}
