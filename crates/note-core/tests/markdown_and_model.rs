use chrono::NaiveDate;
use note_core::clock::{FixedClock, today_in_timezone};
use note_core::config::{ReviewPolicy, VaultConfig};
use note_core::markdown::{NewlineStyle, parse_document_str, serialize_note, split_frontmatter};
use note_core::model::{
    Actor, FreshnessStatus, InactiveReason, MoveInput, NoteMetadata, NoteStatus, Patch,
    TrustInvalidReason, TrustState, UpdateInput, assess_trust, body_digest, compute_review_after,
    evaluate_freshness, normalize_tags,
};
use note_core::search::SearchInput;
use serde_json::json;

const ULID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

fn sample_raw(newline: &str) -> String {
    [
        "---",
        "schema: 1",
        &format!("id: {ULID}"),
        "title: 示例标题",
        "summary: 示例摘要",
        "kind: knowledge",
        "status: active",
        "tags: [Ops, RUST, ops]",
        "aliases: [\"别名\"]",
        "applies_to: [\"v1\"]",
        "created_at: 2026-12-17T09:30:00Z",
        "updated_at: 2026-12-17T09:30:00Z",
        "verified_at: 2026-12-17",
        "verified_by: ai",
        "verification_basis: 本次实测",
        "review_after: 2027-03-17",
        "trust: untrusted",
        "custom_flag: true",
        "extra_list: [a, b]",
        "---",
        "",
        "## 正文",
        "",
        "第一段。",
        "",
    ]
    .join(newline)
}

#[test]
fn frontmatter_roundtrip_preserves_unknown_fields_body_and_crlf() {
    let raw = sample_raw("\r\n");
    let parsed = parse_document_str(&raw, "example");
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    let note = parsed.note.expect("managed note");
    assert_eq!(note.metadata.id, ULID);
    assert_eq!(note.metadata.tags, vec!["ops", "rust"]);
    assert_eq!(note.metadata.verified_by, Some(Actor::Ai));
    assert_eq!(
        note.metadata.review_after,
        NaiveDate::from_ymd_opt(2027, 3, 17)
    );
    assert!(
        note.extra
            .contains_key(serde_yaml_ng::Value::String("custom_flag".into()))
    );
    assert_eq!(parsed.newline, NewlineStyle::CrLf);
    assert!(note.body.starts_with("\r\n## 正文\r\n"));

    let serialized = serialize_note(&note, parsed.newline).expect("serialize");
    assert!(serialized.contains("custom_flag: true"));
    assert!(serialized.contains("extra_list:"));
    assert!(serialized.contains("\r\n## 正文\r\n"));
    let reparsed = parse_document_str(&serialized, "example");
    assert!(reparsed.issues.is_empty(), "{:?}", reparsed.issues);
    let reparsed_note = reparsed.note.expect("reparsed managed note");
    assert_eq!(reparsed_note.metadata, note.metadata);
    assert_eq!(reparsed_note.body, note.body);
    assert_eq!(reparsed_note.extra, note.extra);
}

#[test]
fn frontmatter_parser_handles_bom_and_rejects_bad_documents_as_unmanaged() {
    let bom_raw = format!("\u{feff}{}", sample_raw("\n"));
    let parsed = parse_document_str(&bom_raw, "bom");
    assert!(parsed.note.is_some());
    assert!(split_frontmatter(&bom_raw).is_some());

    for raw in [
        "# 没有 frontmatter\n正文",
        "---\nid: nope\n---\n正文",
        "---\ntitle: [unclosed\n---\n正文",
        "---\n- list\n---\n正文",
        "---\nid: 01ARZ3NDEKTSV4RRFFQ69G5FAV\n---\n",
    ] {
        let parsed = parse_document_str(raw, "fallback-stem");
        assert!(parsed.note.is_none(), "should be unmanaged: {raw}");
        assert!(!parsed.issues.is_empty());
        assert!(!parsed.title_fallback.is_empty());
    }
}

#[test]
fn patch_and_input_defaults_deserialize_as_documented() {
    #[derive(serde::Deserialize)]
    struct PatchDoc {
        #[serde(default)]
        review_after: Patch<NaiveDate>,
    }
    let missing: PatchDoc = serde_json::from_value(json!({})).unwrap();
    assert_eq!(missing.review_after, Patch::Missing);
    let null: PatchDoc = serde_json::from_value(json!({"review_after": null})).unwrap();
    assert_eq!(null.review_after, Patch::Null);
    let value: PatchDoc = serde_json::from_value(json!({"review_after": "2027-01-02"})).unwrap();
    assert_eq!(
        value.review_after,
        Patch::Value(NaiveDate::from_ymd_opt(2027, 1, 2).unwrap())
    );
    let update: UpdateInput = serde_json::from_value(json!({"append": "more"})).unwrap();
    assert!(update.review_after.is_missing());
    assert!(update.expires_at.is_missing());
    assert!(update.superseded_by.is_missing());
    let search: SearchInput = serde_json::from_value(json!({"query": "x"})).unwrap();
    assert_eq!(search.limit, 8);
    assert!(!search.include_untrusted);
    let move_input: MoveInput = serde_json::from_value(json!({
        "id": ULID,
        "expected_revision": "r",
        "new_path": "notes/new.md"
    }))
    .unwrap();
    assert!(move_input.update_backlinks);

    let nullable: UpdateInput = serde_json::from_value(json!({
        "review_after": null,
        "expires_at": "2027-01-01",
        "superseded_by": null
    }))
    .unwrap();
    assert_eq!(nullable.review_after, Patch::Null);
    assert_eq!(
        nullable.expires_at,
        Patch::Value(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap())
    );
    assert_eq!(nullable.superseded_by, Patch::Null);
    let verify: note_core::model::VerifyInput = serde_json::from_value(json!({
        "review_after": null,
        "expires_at": null,
        "review_policy": null
    }))
    .unwrap();
    assert_eq!(verify.review_after, Patch::Null);
    assert_eq!(verify.expires_at, Patch::Null);
    assert!(verify.review_policy.is_none());
}

#[test]
fn today_uses_the_configured_iana_timezone_at_utc_day_boundaries() {
    let clock = FixedClock::from_rfc3339("2026-12-17T16:30:00Z").unwrap();
    assert_eq!(
        today_in_timezone(&clock, "Asia/Shanghai").unwrap(),
        NaiveDate::from_ymd_opt(2026, 12, 18).unwrap()
    );
    assert_eq!(
        today_in_timezone(&clock, "UTC").unwrap(),
        NaiveDate::from_ymd_opt(2026, 12, 17).unwrap()
    );
    assert_eq!(
        today_in_timezone(&clock, "America/Los_Angeles").unwrap(),
        NaiveDate::from_ymd_opt(2026, 12, 17).unwrap()
    );
    let just_before = FixedClock::from_rfc3339("2026-12-17T15:59:59Z").unwrap();
    assert_eq!(
        today_in_timezone(&just_before, "Asia/Shanghai").unwrap(),
        NaiveDate::from_ymd_opt(2026, 12, 17).unwrap()
    );
    assert!(today_in_timezone(&clock, "Not/AZone").is_err());
}

fn base_meta() -> NoteMetadata {
    NoteMetadata::new(
        ULID.to_string(),
        "Title".into(),
        chrono::DateTime::parse_from_rfc3339("2026-12-17T10:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc),
    )
}

#[test]
fn freshness_boundaries_and_priority_are_exact() {
    let mut meta = base_meta();
    let review_day = NaiveDate::from_ymd_opt(2027, 3, 17).unwrap();
    let expiry_day = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
    meta.verified_at = Some(NaiveDate::from_ymd_opt(2026, 12, 17).unwrap());
    meta.review_after = Some(review_day);
    meta.expires_at = Some(expiry_day);

    let day_before = NaiveDate::from_ymd_opt(2027, 3, 16).unwrap();
    assert_eq!(
        evaluate_freshness(&meta, day_before).status,
        FreshnessStatus::Fresh
    );
    // review_after is inclusive: on the date itself it is review_due.
    assert_eq!(
        evaluate_freshness(&meta, review_day).status,
        FreshnessStatus::ReviewDue
    );
    // expires_at is inclusive: still not expired on its day,
    // but review_due still takes priority over fresh.
    assert_eq!(
        evaluate_freshness(&meta, expiry_day).status,
        FreshnessStatus::ReviewDue
    );
    let day_after = NaiveDate::from_ymd_opt(2027, 4, 2).unwrap();
    assert_eq!(
        evaluate_freshness(&meta, day_after).status,
        FreshnessStatus::Expired
    );

    let mut unverified = meta.clone();
    unverified.verified_at = None;
    unverified.expires_at = None;
    assert_eq!(
        evaluate_freshness(&unverified, day_after).status,
        FreshnessStatus::Unverified
    );

    let mut archived = meta.clone();
    archived.status = NoteStatus::Archived;
    let info = evaluate_freshness(&archived, day_after);
    assert_eq!(info.status, FreshnessStatus::Inactive);
    assert_eq!(info.inactive_reason, Some(InactiveReason::Archived));

    let mut deprecated = meta.clone();
    deprecated.status = NoteStatus::Deprecated;
    assert_eq!(
        evaluate_freshness(&deprecated, day_before).inactive_reason,
        Some(InactiveReason::Deprecated)
    );
    let mut superseded = meta.clone();
    superseded.superseded_by = Some("01ARZ3NDEKTSV4RRFFQ69G5FAW".into());
    assert_eq!(
        evaluate_freshness(&superseded, day_before).inactive_reason,
        Some(InactiveReason::Superseded)
    );
    // Inactive has priority over expired.
    assert_eq!(
        evaluate_freshness(&archived, day_after).status,
        FreshnessStatus::Inactive
    );
}

#[test]
fn trust_digest_binding_and_review_policies() {
    let meta = base_meta();
    let body = "content";
    let mut reviewed = meta.clone();
    reviewed.trust = TrustState::Trusted;
    reviewed.trust_reviewed_by = Some(Actor::Ai);
    reviewed.trust_reviewed_at = Some(meta.created_at);
    reviewed.trust_review_basis = Some("checked sources".into());
    reviewed.trust_body_digest = Some(body_digest(body));
    let ok = assess_trust(&reviewed, body);
    assert_eq!(ok.effective, TrustState::Trusted);
    assert!(ok.invalid_reason.is_none());
    let changed = assess_trust(&reviewed, "content changed");
    assert_eq!(changed.effective, TrustState::Untrusted);
    assert_eq!(
        changed.invalid_reason,
        Some(TrustInvalidReason::BodyChanged)
    );
    let mut incomplete = reviewed.clone();
    incomplete.trust_review_basis = None;
    let missing = assess_trust(&incomplete, body);
    assert_eq!(
        missing.invalid_reason,
        Some(TrustInvalidReason::ReviewFieldsMissing)
    );
    assert_eq!(assess_trust(&meta, body).effective, TrustState::Untrusted);

    let config = VaultConfig::default();
    let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
    assert_eq!(
        compute_review_after(&config, today, Some(ReviewPolicy::Fast), &Patch::Missing).unwrap(),
        NaiveDate::from_ymd_opt(2027, 3, 17)
    );
    assert_eq!(
        compute_review_after(&config, today, Some(ReviewPolicy::Normal), &Patch::Missing).unwrap(),
        NaiveDate::from_ymd_opt(2027, 6, 15)
    );
    assert_eq!(
        compute_review_after(&config, today, Some(ReviewPolicy::Slow), &Patch::Missing).unwrap(),
        NaiveDate::from_ymd_opt(2027, 12, 17)
    );
    assert_eq!(
        compute_review_after(&config, today, Some(ReviewPolicy::None), &Patch::Missing).unwrap(),
        None
    );
    assert_eq!(
        compute_review_after(&config, today, None, &Patch::Null).unwrap(),
        None
    );
    assert_eq!(
        compute_review_after(&config, today, None, &Patch::Value(today)).unwrap(),
        Some(today)
    );
    assert!(
        compute_review_after(
            &config,
            today,
            Some(ReviewPolicy::Fast),
            &Patch::Value(today)
        )
        .is_err()
    );
    assert_eq!(
        normalize_tags([" Ops ".into(), "ops".into(), "".into(), "Rust".into()]),
        vec!["ops", "rust"]
    );
}
