#![cfg(debug_assertions)]
//! Simulated power-loss / abrupt-process-termination tests.
//!
//! Debug/test builds expose `NOTE_TEST_FAULT` hooks in `note-core` that abort
//! at precise durability boundaries (or inject an I/O failure). Each scenario
//! runs the real `note` binary in a child process, lets it die without cleanup
//! or unwinding, then verifies the on-disk state and recovery with fresh
//! processes.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use note_core::model::{UpdateInput, WriteContext};
use note_core::{ErrorCode, NoteService};
use serde_json::{Value, json};
use tempfile::TempDir;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_note")
}

struct TestVault {
    _temp: TempDir,
    vault: PathBuf,
    cache: PathBuf,
}

impl TestVault {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let vault = temp.path().join("vault");
        let cache = temp.path().join("cache");
        let env = Self {
            _temp: temp,
            vault,
            cache,
        };
        let init = env.run_json(&["init", "--timezone", "UTC"]);
        assert_eq!(init["initialized"], true);
        env
    }

    fn command(&self) -> Command {
        let mut command = Command::new(exe());
        command
            .arg("--vault")
            .arg(&self.vault)
            .arg("--cache-dir")
            .arg(&self.cache);
        command
    }

    fn run_with_fault(&self, args: &[&str], fault: Option<&str>) -> Output {
        let mut command = self.command();
        command.args(args);
        if let Some(fault) = fault {
            command.env("NOTE_TEST_FAULT", fault);
        }
        command.output().unwrap()
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_with_fault(args, None)
    }

    fn run_json(&self, args: &[&str]) -> Value {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "note {:?} failed ({:?}): stdout={} stderr={}",
            args,
            output.status.code(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap_or_else(|err| {
            panic!(
                "invalid JSON from {:?}: {err}; stdout={}",
                args,
                String::from_utf8_lossy(&output.stdout)
            )
        })
    }

    fn create_verified(&self, title: &str, body: &str, path: &str) -> Value {
        let created = self.run_json(&[
            "create",
            title,
            "--body",
            body,
            "--verified",
            "--verification-basis",
            "crash recovery fixture",
            "--path",
            path,
        ]);
        assert_eq!(created["created"], true);
        created
    }

    fn trust(&self, id: &str, revision: &str) -> Value {
        self.run_json(&[
            "trust",
            id,
            "--expected-revision",
            revision,
            "--trusted",
            "true",
            "--basis",
            "crash recovery fixture review",
        ])
    }

    fn assert_crashed(&self, output: &Output, label: &str) {
        assert!(
            !output.status.success(),
            "{label} was expected to abort; stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            output.stdout.is_empty(),
            "{label} should die before printing a successful result; stdout={}",
            String::from_utf8_lossy(&output.stdout)
        );
    }

    fn temp_file_count(&self) -> usize {
        count_temp_files(&self.vault) + count_temp_files(&self.cache)
    }
}

fn count_temp_files(root: &Path) -> usize {
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    let mut count = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            count += count_temp_files(&path);
        } else if meta.is_file() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(".note-tmp-") && name.ends_with(".tmp") {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn crash_during_markdown_atomic_write_preserves_last_committed_source_and_cleans_orphans() {
    let env = TestVault::new();
    let created = env.create_verified("Power-loss write", "powerwrite-v0", "notes/power-write.md");
    let id = created["id"].as_str().unwrap().to_string();
    let mut revision = created["revision"].as_str().unwrap().to_string();
    let note_path = env.vault.join("notes/power-write.md");
    let mut expected_bytes = fs::read(&note_path).unwrap();

    for point in [
        "atomic:after_temp_create",
        "atomic:partial_temp",
        "atomic:before_temp_sync",
        "atomic:before_replace",
    ] {
        let fault = format!("abort:{point}|notes/power-write.md");
        let new_body = format!("powerwrite-new-after-{point}");
        let output = env.run_with_fault(
            &[
                "update",
                &id,
                "--expected-revision",
                &revision,
                "--body",
                &new_body,
            ],
            Some(&fault),
        );
        env.assert_crashed(&output, point);

        // The target is still the complete previous version; no torn prefix
        // or partial frontmatter reached the source file.
        assert_eq!(
            fs::read(&note_path).unwrap(),
            expected_bytes,
            "crash at {point} must leave the previously committed bytes intact"
        );
        assert!(
            env.temp_file_count() >= 1,
            "crash at {point} should leave an orphan temp file before recovery"
        );

        // A fresh process cleans the orphan before doing business work.
        let doctor = env.run_json(&["doctor", "--check"]);
        assert_eq!(doctor["cache"]["available"], true);
        assert_eq!(doctor["summary"]["broken_links"], 0);
        assert_eq!(
            env.temp_file_count(),
            0,
            "orphan temp files remain after recovery at {point}"
        );
        let read = env.run_json(&["read", "--id", &id]);
        assert_eq!(read["revision"], revision);
        assert_eq!(fs::read(&note_path).unwrap(), expected_bytes);

        // Recovery is fully usable: a normal update succeeds and advances the
        // revision cleanly.
        let updated = env.run_json(&[
            "update",
            &id,
            "--expected-revision",
            &revision,
            "--body",
            &format!("powerwrite-committed-after-{point}"),
        ]);
        let next_revision = updated["revision"].as_str().unwrap().to_string();
        assert_ne!(next_revision, revision);
        revision = next_revision;
        expected_bytes = fs::read(&note_path).unwrap();
        let read = env.run_json(&["read", "--id", &id]);
        assert_eq!(read["body"], format!("powerwrite-committed-after-{point}"));
    }
    assert_eq!(env.temp_file_count(), 0);
}

#[test]
fn crash_after_replace_commits_new_source_and_reconciles_stale_index() {
    let env = TestVault::new();
    let created = env.create_verified(
        "Power-loss replace",
        "aurorafalcon",
        "notes/power-replace.md",
    );
    let id = created["id"].as_str().unwrap().to_string();
    let old_revision = created["revision"].as_str().unwrap().to_string();
    let trusted = env.trust(&id, &old_revision);
    let trusted_revision = trusted["revision"].as_str().unwrap().to_string();
    let note_path = env.vault.join("notes/power-replace.md");

    assert_eq!(
        env.run_json(&["search", "aurorafalcon"])["results"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let output = env.run_with_fault(
        &[
            "update",
            &id,
            "--expected-revision",
            &trusted_revision,
            "--body",
            "borealisowl complete post-replace body",
        ],
        Some("abort:atomic:after_replace|notes/power-replace.md"),
    );
    env.assert_crashed(&output, "atomic:after_replace");

    // The rename/replace already happened: the source is the complete new
    // version, even though the process died before index sync.
    let raw = fs::read_to_string(&note_path).unwrap();
    assert!(raw.contains("borealisowl complete post-replace body"));
    assert!(raw.contains("trust: untrusted"));
    assert_eq!(env.temp_file_count(), 0);

    // The old revision is no longer valid; the old index entry must not make
    // the crashed write look rolled back.
    let stale_update = env.run(&[
        "update",
        &id,
        "--expected-revision",
        &trusted_revision,
        "--body",
        "must not overwrite",
    ]);
    assert!(!stale_update.status.success());
    assert!(
        String::from_utf8_lossy(&stale_update.stderr).contains("REVISION_CONFLICT"),
        "{}",
        String::from_utf8_lossy(&stale_update.stderr)
    );

    // Default search must reconcile the crashed write and honor the trust
    // invalidation; the stale trusted index entry cannot surface the note.
    let default = env.run_json(&["search", "borealisowl"]);
    assert_eq!(default["results"].as_array().unwrap().len(), 0);
    assert_eq!(default["omitted_untrusted"], 1);
    let old = env.run_json(&["search", "aurorafalcon"]);
    assert_eq!(old["results"].as_array().unwrap().len(), 0);
    let relaxed = env.run_json(&["search", "borealisowl", "--include-untrusted"]);
    assert_eq!(relaxed["results"].as_array().unwrap().len(), 1);
    assert_eq!(relaxed["results"][0]["id"], id);
    assert_eq!(relaxed["results"][0]["trust"]["effective"], "untrusted");
    assert_eq!(relaxed["results"][0]["trust"]["declared"], "untrusted");
    assert_eq!(env.temp_file_count(), 0);
    let doctor = env.run_json(&["doctor", "--check"]);
    assert_eq!(doctor["summary"]["broken_links"], 0);
    assert_eq!(doctor["cache"]["available"], true);
}

#[test]
fn simulated_lost_replace_after_power_loss_reconciles_index_back_to_source() {
    let env = TestVault::new();
    let created = env.create_verified(
        "Lost rename model",
        "ambercomet original source",
        "notes/lost-rename.md",
    );
    let id = created["id"].as_str().unwrap().to_string();
    let original_revision = created["revision"].as_str().unwrap().to_string();
    let trusted = env.trust(&id, &original_revision);
    let trusted_revision = trusted["revision"].as_str().unwrap().to_string();
    let note_path = env.vault.join("notes/lost-rename.md");
    let old_source_bytes = fs::read(&note_path).unwrap();

    // A normal update commits both the Markdown and the new index/manifest.
    let updated = env.run_json(&[
        "update",
        &id,
        "--expected-revision",
        &trusted_revision,
        "--body",
        "cobaltcomet updated source",
    ]);
    let new_revision = updated["revision"].as_str().unwrap().to_string();
    assert_ne!(new_revision, trusted_revision);
    let found = env.run_json(&["search", "cobaltcomet", "--include-untrusted"]);
    assert_eq!(found["results"].as_array().unwrap().len(), 1);

    // Model a power loss where the Markdown directory entry reverts to the
    // previous file while the cache (written elsewhere) still holds v1.
    // Restoring the exact old source bytes reproduces that legal on-disk
    // ordering without physical power loss.
    fs::write(&note_path, &old_source_bytes).unwrap();

    // Source Markdown is authoritative: a fresh process reconciles the cache
    // back to v0, including the still-valid trust metadata in those bytes.
    let old_default = env.run_json(&["search", "ambercomet"]);
    assert_eq!(old_default["results"].as_array().unwrap().len(), 1);
    assert_eq!(old_default["results"][0]["id"], id);
    assert_eq!(old_default["results"][0]["trust"]["effective"], "trusted");
    assert_eq!(old_default["results"][0]["freshness"], "fresh");
    let gone = env.run_json(&["search", "cobaltcomet", "--include-untrusted"]);
    assert_eq!(gone["results"].as_array().unwrap().len(), 0);
    let read = env.run_json(&["read", "--id", &id]);
    assert_eq!(read["revision"], trusted_revision);
    assert_eq!(read["body"], "ambercomet original source");
    assert_eq!(env.temp_file_count(), 0);
}

#[test]
fn crash_during_delete_recovers_from_pending_and_after_unlink_states() {
    let env = TestVault::new();
    let log_path = env.vault.join(".note/idempotency/deletes.json");

    // A: abrupt termination after the pending delete record is durable but
    // before the note file is unlinked.
    let created = env.create_verified(
        "Delete after pending",
        "delete-pending-token",
        "notes/delete-after-pending.md",
    );
    let id = created["id"].as_str().unwrap().to_string();
    let rev = created["revision"].as_str().unwrap().to_string();
    let note_path = env.vault.join("notes/delete-after-pending.md");
    let output = env.run_with_fault(
        &[
            "delete",
            &id,
            "--expected-revision",
            &rev,
            "--idempotency-key",
            "crash-pending-key",
        ],
        Some("abort:delete:after_pending|notes/delete-after-pending.md"),
    );
    env.assert_crashed(&output, "delete:after_pending");
    assert!(note_path.exists());
    let log: Value = serde_json::from_slice(&fs::read(&log_path).unwrap()).unwrap();
    assert_eq!(log["entries"]["crash-pending-key"]["pending"], true);
    assert_eq!(
        log["entries"]["crash-pending-key"]["revision_before"],
        Value::Null
    );

    let retried = env.run_json(&[
        "delete",
        &id,
        "--expected-revision",
        &rev,
        "--idempotency-key",
        "crash-pending-key",
    ]);
    assert_eq!(retried["deleted"], true);
    assert_eq!(retried["already_deleted"], false);
    assert!(!note_path.exists());
    assert!(!env.vault.join(".note/trash").exists());
    let log: Value = serde_json::from_slice(&fs::read(&log_path).unwrap()).unwrap();
    assert_eq!(log["entries"]["crash-pending-key"]["pending"], false);
    let read_after = env.run(&["read", "--id", &id]);
    assert!(!read_after.status.success());
    assert!(String::from_utf8_lossy(&read_after.stderr).contains("NOT_FOUND"));

    // B: abrupt termination after unlink but before the record flips from
    // pending to completed. The next retry must finish idempotently and let
    // reconciliation remove the stale index entry.
    let created = env.create_verified(
        "Delete after unlink",
        "delete-unlinked-token",
        "notes/delete-after-unlink.md",
    );
    let id = created["id"].as_str().unwrap().to_string();
    let rev = created["revision"].as_str().unwrap().to_string();
    let note_path = env.vault.join("notes/delete-after-unlink.md");
    let output = env.run_with_fault(
        &[
            "delete",
            &id,
            "--expected-revision",
            &rev,
            "--idempotency-key",
            "crash-unlink-key",
        ],
        Some("abort:delete:after_unlink|notes/delete-after-unlink.md"),
    );
    env.assert_crashed(&output, "delete:after_unlink");
    assert!(!note_path.exists());
    let log: Value = serde_json::from_slice(&fs::read(&log_path).unwrap()).unwrap();
    assert_eq!(log["entries"]["crash-unlink-key"]["pending"], true);

    let retried = env.run_json(&[
        "delete",
        &id,
        "--expected-revision",
        &rev,
        "--idempotency-key",
        "crash-unlink-key",
    ]);
    assert_eq!(retried["deleted"], true);
    assert_eq!(retried["already_deleted"], true);
    let log: Value = serde_json::from_slice(&fs::read(&log_path).unwrap()).unwrap();
    assert_eq!(log["entries"]["crash-unlink-key"]["pending"], false);
    let doctor = env.run_json(&["doctor", "--check"]);
    assert_eq!(doctor["cache"]["available"], true);
    let search = env.run_json(&["search", "delete-unlinked-token", "--include-untrusted"]);
    assert_eq!(search["results"].as_array().unwrap().len(), 0);
    assert_eq!(env.temp_file_count(), 0);
    assert!(!env.vault.join(".note/trash").exists());
}

fn generation_dirs(cache: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(cache)
        .unwrap()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (entry.file_type().ok()?.is_dir() && name.starts_with("gen-")).then_some(name)
        })
        .collect();
    names.sort();
    names
}

#[test]
fn crash_during_index_generation_switch_and_incremental_commit_recovers() {
    let env = TestVault::new();
    let created = env.create_verified("Index crash", "quasarplume", "notes/index-crash.md");
    let id = created["id"].as_str().unwrap().to_string();
    let rev = created["revision"].as_str().unwrap().to_string();
    let trusted = env.trust(&id, &rev);
    assert_eq!(trusted["freshness"], "fresh");
    assert_eq!(
        env.run_json(&["search", "quasarplume"])["results"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let status = env.run_json(&["index", "status"]);
    let cache_dir = PathBuf::from(status["cache_dir"].as_str().unwrap());
    assert!(cache_dir.starts_with(&env.cache));
    let current_path = cache_dir.join("CURRENT");
    let original_current = fs::read_to_string(&current_path).unwrap();
    assert_eq!(generation_dirs(&cache_dir).len(), 1);

    // 1) Crash after a complete new generation is written but before CURRENT
    // switches. The old generation remains served; the orphan is collected on
    // the next successful reconcile.
    let output = env.run_with_fault(
        &["reindex"],
        Some("abort:index:before_current_switch|cache"),
    );
    env.assert_crashed(&output, "index:before_current_switch");
    assert_eq!(fs::read_to_string(&current_path).unwrap(), original_current);
    assert_eq!(
        generation_dirs(&cache_dir).len(),
        2,
        "rebuild crash should leave the old current plus an unreferenced generation"
    );
    let recovered = env.run_json(&["search", "quasarplume"]);
    assert_eq!(recovered["results"].as_array().unwrap().len(), 1);
    let dirs = generation_dirs(&cache_dir);
    assert_eq!(dirs, vec![original_current.trim().to_string()]);
    assert_eq!(env.temp_file_count(), 0);

    // 2) Crash after the incremental Tantivy commit but before manifest.json.
    // The index is ahead of the manifest; the next reconcile repeats the
    // idempotent upsert and removes the old search term.
    let note_path = env.vault.join("notes/index-crash.md");
    let raw = fs::read_to_string(&note_path).unwrap();
    fs::write(&note_path, raw.replace("quasarplume", "zephyrlark")).unwrap();
    let generation_dir = cache_dir.join(original_current.trim());
    let manifest_path = generation_dir.join("manifest.json");
    let manifest_before = fs::read(&manifest_path).unwrap();
    let output = env.run_with_fault(
        &["search", "zephyrlark", "--include-untrusted"],
        Some("abort:index:after_commit_before_manifest|gen-"),
    );
    env.assert_crashed(&output, "index:after_commit_before_manifest");
    assert_eq!(
        fs::read(&manifest_path).unwrap(),
        manifest_before,
        "manifest must still be the old one after crash between commit and manifest write"
    );
    assert_eq!(env.temp_file_count(), 0);
    let default = env.run_json(&["search", "zephyrlark"]);
    assert_eq!(default["results"].as_array().unwrap().len(), 0);
    assert_eq!(default["omitted_untrusted"], 1);
    let recovered = env.run_json(&["search", "zephyrlark", "--include-untrusted"]);
    assert_eq!(recovered["results"].as_array().unwrap().len(), 1);
    assert_eq!(recovered["results"][0]["trust"]["effective"], "untrusted");
    assert_eq!(
        recovered["results"][0]["trust"]["invalid_reason"],
        "body_changed"
    );
    let old_term = env.run_json(&["search", "quasarplume", "--include-untrusted"]);
    assert_eq!(old_term["results"].as_array().unwrap().len(), 0);
    assert_ne!(fs::read(&manifest_path).unwrap(), manifest_before);
    let doctor = env.run_json(&["doctor", "--check"]);
    assert_eq!(doctor["cache"]["available"], true);
    assert_eq!(generation_dirs(&cache_dir).len(), 1);
    assert_eq!(env.temp_file_count(), 0);
}

#[test]
fn lease_invalidation_double_failure_returns_warning_and_old_token_still_recoverable() {
    let env = TestVault::new();
    let created = env.create_verified(
        "Lease double failure",
        "lease-double-v0",
        "notes/lease-double.md",
    );
    let id = created["id"].as_str().unwrap().to_string();
    let rev = created["revision"].as_str().unwrap().to_string();

    // Acquire through the normal CLI, then have a separate child process fail
    // every atomic replace under `.note/leases` while performing a human save.
    let grant = env.run_json(&["lease", "acquire", &id, "--ttl-seconds", "120"]);
    let token = grant["token"].as_str().unwrap().to_string();
    assert_eq!(grant["fencing"], 1);

    let output = env.run_with_fault(
        &[
            "update",
            &id,
            "--expected-revision",
            &rev,
            "--body",
            "lease-double-v1-human-save",
        ],
        Some("fail:atomic:replace|.note/leases"),
    );
    assert!(
        output.status.success(),
        "human save must succeed even when lease invalidation fails: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let saved: Value = serde_json::from_slice(&output.stdout).unwrap();
    let human_rev = saved["revision"].as_str().unwrap().to_string();
    let warnings: Vec<&str> = saved["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("lease invalidation failed")),
        "human save must surface the degraded invalidation: {warnings:?}"
    );
    assert!(
        !env.vault
            .join(".note/leases")
            .join(format!("{id}.revoked"))
            .exists()
    );
    assert_eq!(env.temp_file_count(), 0);

    // The warning is real: because neither the lease record nor the fallback
    // marker could be written, the old token was not revoked by this write.
    // A new service instance (without the debug fault env) still accepts it.
    let svc = NoteService::open_system(&env.vault, Some(env.cache.clone())).unwrap();
    let active = svc
        .lease_status(&id)
        .unwrap()
        .expect("old lease still active");
    assert_eq!(active.fencing, 1);
    let ai_update = svc
        .update(
            &id,
            &human_rev,
            UpdateInput {
                body: Some("old-token accepted during degraded state".into()),
                ..UpdateInput::default()
            },
            &WriteContext::ai(Some(token.clone())),
        )
        .unwrap();
    assert_ne!(ai_update.revision, human_rev);
    let read = env.run_json(&["read", "--id", &id]);
    assert_eq!(read["body"], "old-token accepted during degraded state");

    // Recovery: a takeover now succeeds, and the old token is then rejected
    // with LEASE_LOST even though the revision is current.
    let takeover = env.run_json(&["lease", "takeover", &id]);
    assert_eq!(takeover["invalidated"], true);
    let old_rev = read["revision"].as_str().unwrap().to_string();
    let lost = svc
        .update(
            &id,
            &old_rev,
            UpdateInput {
                title: Some("must be rejected".into()),
                ..UpdateInput::default()
            },
            &WriteContext::ai(Some(token)),
        )
        .unwrap_err();
    assert_eq!(lost.code, ErrorCode::LeaseLost);
    assert_eq!(env.temp_file_count(), 0);
}

#[test]
fn crash_during_move_is_idempotent_on_retry_and_leaves_stale_links_for_doctor() {
    // A: crash before the atomic move -> source and inbound links untouched.
    let env = TestVault::new();
    let target = env.create_verified(
        "Move Crash Target",
        "moveatomicplum original body",
        "notes/move-src-before.md",
    );
    let target_id = target["id"].as_str().unwrap().to_string();
    let target_rev = target["revision"].as_str().unwrap().to_string();
    let linker = env.create_verified(
        "Move Before Linker",
        "[target](move-src-before.md)",
        "notes/move-before-linker.md",
    );
    let linker_id = linker["id"].as_str().unwrap().to_string();
    let linker_rev = linker["revision"].as_str().unwrap().to_string();
    let linker_path = env.vault.join("notes/move-before-linker.md");
    let linker_bytes = fs::read(&linker_path).unwrap();
    let before_src = env.vault.join("notes/move-src-before.md");
    let before_dst = env.vault.join("notes/move-dst-before.md");
    let source_bytes = fs::read(&before_src).unwrap();

    let output = env.run_with_fault(
        &[
            "move",
            &target_id,
            "--expected-revision",
            &target_rev,
            "--new-path",
            "notes/move-dst-before.md",
        ],
        Some("abort:move:before_move|notes/move-dst-before.md"),
    );
    env.assert_crashed(&output, "move:before_move");
    assert!(before_src.exists());
    assert!(!before_dst.exists());
    assert_eq!(fs::read(&before_src).unwrap(), source_bytes);
    assert_eq!(fs::read(&linker_path).unwrap(), linker_bytes);

    // Retry after recovery succeeds normally and rewrites the inbound link.
    let moved = env.run_json(&[
        "move",
        &target_id,
        "--expected-revision",
        &target_rev,
        "--new-path",
        "notes/move-dst-before.md",
    ]);
    assert_eq!(moved["new_path"], "notes/move-dst-before.md");
    assert_eq!(
        moved["backlinks"]["updated"],
        json!(["notes/move-before-linker.md"])
    );
    let linker_text = fs::read_to_string(&linker_path).unwrap();
    assert!(linker_text.contains("move-dst-before.md"));
    let linker_after = env.run_json(&["read", "--id", &linker_id]);
    assert_ne!(linker_after["revision"], linker_rev);
    let doctor = env.run_json(&["doctor", "--check"]);
    assert_eq!(doctor["summary"]["broken_links"], 0);

    // B: crash after the atomic rename/move but before backlinks + index sync.
    // Target bytes are preserved; a fresh process reconciles the index and
    // doctor reports the unrepaired inbound link. Retrying the same move is
    // an idempotent success at the new path, not a second rename.
    let target = env.create_verified(
        "Move Crash After",
        "moveafterquill original body",
        "notes/move-src-after.md",
    );
    let after_id = target["id"].as_str().unwrap().to_string();
    let after_rev = target["revision"].as_str().unwrap().to_string();
    let after_bytes = fs::read(env.vault.join("notes/move-src-after.md")).unwrap();
    env.create_verified(
        "Move After Linker",
        "[target](move-src-after.md)",
        "notes/move-after-linker.md",
    );
    let before_src = env.vault.join("notes/move-src-after.md");
    let after_dst = env.vault.join("notes/move-dst-after.md");
    let output = env.run_with_fault(
        &[
            "move",
            &after_id,
            "--expected-revision",
            &after_rev,
            "--new-path",
            "notes/move-dst-after.md",
        ],
        Some("abort:move:after_move|notes/move-dst-after.md"),
    );
    env.assert_crashed(&output, "move:after_move");
    assert!(!before_src.exists());
    assert_eq!(fs::read(&after_dst).unwrap(), after_bytes);
    let doctor = env.run_json(&["doctor", "--check"]);
    assert_eq!(doctor["cache"]["available"], true);
    assert!(doctor["summary"]["broken_links"].as_u64().unwrap() >= 1);
    let found = env.run_json(&["search", "moveafterquill", "--include-untrusted"]);
    assert_eq!(found["results"].as_array().unwrap().len(), 1);
    assert_eq!(found["results"][0]["id"], after_id);
    assert_eq!(found["results"][0]["path"], "notes/move-dst-after.md");

    let retried = env.run_json(&[
        "move",
        &after_id,
        "--expected-revision",
        &after_rev,
        "--new-path",
        "notes/move-dst-after.md",
    ]);
    assert_eq!(retried["old_path"], "notes/move-dst-after.md");
    assert_eq!(retried["new_path"], "notes/move-dst-after.md");
    assert_eq!(fs::read(&after_dst).unwrap(), after_bytes);
    // Links were not rewritten before the crash; retry is only a successful
    // no-op move, so doctor continues to surface the stale inbound link.
    let doctor = env.run_json(&["doctor", "--check"]);
    assert!(doctor["summary"]["broken_links"].as_u64().unwrap() >= 1);
    assert_eq!(env.temp_file_count(), 0);
}
