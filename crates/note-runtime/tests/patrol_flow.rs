//! Patrol integration tests: read-only doctor-based findings, scope switches,
//! dedupe/recovery, notification policy (fake notifier only), persistence and
//! the real scheduler thread catching up a missed daily run exactly once.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::time::{Duration, Instant};

use chrono::{Duration as ChronoDuration, NaiveDate, Utc};
use common::*;
use note_core::NoteService;
use note_core::model::{Patch, UpdateInput, WriteContext};
use note_runtime::patrol::SYSTEM_NOTIFICATION_TITLE;
use note_runtime::{
    DesktopSettings, InAppNotification, NavigationTarget, PatrolRun, PatrolSchedule, PatrolScope,
    RuntimeEvent,
};

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("valid date")
}

fn add_review_due(env: &TestEnv, title: &str) -> String {
    env.add_note_with(title, &format!("Body of {title}."), |input| {
        input.verified = true;
        input.verification_basis = Some("test verification".into());
        input.review_after = Some(date(2026, 6, 1));
    })
}

fn add_expired(env: &TestEnv, title: &str) -> String {
    env.add_note_with(title, &format!("Body of {title}."), |input| {
        input.verified = true;
        input.verification_basis = Some("test verification".into());
        input.expires_at = Some(date(2026, 6, 10));
    })
}

fn add_clean(env: &TestEnv, title: &str) -> String {
    env.add_note_with(title, &format!("Body of {title}."), |input| {
        input.verified = true;
        input.verification_basis = Some("test verification".into());
        input.review_after = Some(date(2026, 12, 1));
    })
}

fn set_review_after(note: &NoteService, id: &str, review_after: Option<NaiveDate>) {
    let read = note.read_by_id(id).expect("read note");
    let input = UpdateInput {
        review_after: match review_after {
            Some(value) => Patch::Value(value),
            None => Patch::Null,
        },
        ..UpdateInput::default()
    };
    note.update(id, &read.revision, input, &WriteContext::human())
        .expect("update review_after");
}

fn keys_of(run: &PatrolRun) -> Vec<&str> {
    run.findings
        .iter()
        .map(|finding| finding.key.as_str())
        .collect()
}

#[test]
fn patrol_run_now_dedupes_recovers_renotifies_and_never_writes_vault() {
    let env = TestEnv::new();
    let alpha = add_review_due(&env, "Alpha");
    let beta = add_expired(&env, "Beta");
    let gamma = env.add_note("Gamma", "See [[Does Not Exist]] for details.");
    let _delta = add_clean(&env, "Delta");
    let alpha_path = env.note.read_by_id(&alpha).unwrap().path;
    let beta_path = env.note.read_by_id(&beta).unwrap().path;
    let gamma_path = env.note.read_by_id(&gamma).unwrap().path;
    let vault_config_before = fs::read(env.vault.join(".note").join("config.toml")).unwrap();

    let mut runtime = env.runtime();
    let mut settings = runtime.settings().clone();
    settings.background.system_notifications = true;
    runtime.update_settings(settings.clone()).unwrap();

    let before_runs = env.vault_snapshot();

    // First run: three findings, all new, summary-only system notification.
    let run = runtime.run_patrol_now().unwrap();
    let expected_keys = vec![
        format!("expired:{beta_path}"),
        format!("issue:broken_link:path:{gamma_path}"),
        format!("review_due:{alpha_path}"),
    ];
    assert_eq!(keys_of(&run), expected_keys);
    assert_eq!(run.total_findings, 3);
    assert_eq!(run.new_findings, 3);
    for title in ["Alpha", "Beta", "Gamma", "Delta"] {
        assert!(
            !run.summary.contains(title),
            "summary leaks title: {}",
            run.summary
        );
    }
    assert!(run.summary.contains('3'), "{}", run.summary);
    assert!(run.notified_system);
    assert_eq!(run.system_notification_error, None);

    let attempts = env.notifier.attempts();
    assert_eq!(attempts.len(), 1);
    assert_eq!(attempts[0].0, SYSTEM_NOTIFICATION_TITLE);
    assert_eq!(attempts[0].1, run.summary);
    for title in ["Alpha", "Beta", "Gamma"] {
        assert!(
            !attempts[0].1.contains(title),
            "default notification has a title: {}",
            attempts[0].1
        );
    }

    assert_eq!(runtime.notifications().len(), 1);
    let notification = runtime.notifications()[0].clone();
    assert!(!notification.read);
    assert_eq!(notification.body, run.summary);
    assert_eq!(notification.title, "巡检发现 3 个新问题");
    assert_eq!(notification.target, NavigationTarget::Expired);
    assert_eq!(notification.created_at, run.finished_at);
    assert_eq!(runtime.recent_patrol().unwrap().id, run.id);

    let events = runtime.poll_events();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, RuntimeEvent::PatrolCompleted(r) if r.id == run.id)),
        "{events:?}"
    );
    assert!(
        events.iter().any(
            |event| matches!(event, RuntimeEvent::NotificationAdded(n) if n.id == notification.id)
        ),
        "{events:?}"
    );

    // Patrol only read the vault; its state lives in the config dir.
    assert_eq!(
        env.vault_snapshot(),
        before_runs,
        "patrol must not modify vault files"
    );
    assert!(env.config_file().exists());
    assert!(env.paths.patrol_state_path().exists());

    // Second run: same findings, nothing new, no duplicate notification.
    let second = runtime.run_patrol_now().unwrap();
    assert_eq!(second.total_findings, 3);
    assert_eq!(second.new_findings, 0);
    assert!(!second.notified_system);
    assert_eq!(second.system_notification_error, None);
    assert_ne!(second.id, run.id);
    assert_eq!(env.notifier.attempts().len(), 1);
    assert_eq!(runtime.notifications().len(), 1);
    let events = runtime.poll_events();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, RuntimeEvent::PatrolCompleted(r) if r.id == second.id)),
        "{events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, RuntimeEvent::NotificationAdded(_)))
    );
    assert_eq!(env.vault_snapshot(), before_runs);

    // Recover Alpha (allowed external edit, not done by patrol): key leaves the
    // notified set and produces no notification for the remaining findings.
    set_review_after(&env.note, &alpha, None);
    let third = runtime.run_patrol_now().unwrap();
    assert_eq!(third.total_findings, 2);
    assert_eq!(third.new_findings, 0);
    assert_eq!(
        keys_of(&third),
        vec![
            format!("expired:{beta_path}"),
            format!("issue:broken_link:path:{gamma_path}")
        ]
    );
    assert_eq!(runtime.notifications().len(), 1);
    assert_eq!(env.notifier.attempts().len(), 1);

    // Reintroduce the same problem: same stable key, notifies again.
    set_review_after(&env.note, &alpha, Some(date(2026, 6, 1)));
    let fourth = runtime.run_patrol_now().unwrap();
    assert_eq!(fourth.total_findings, 3);
    assert_eq!(fourth.new_findings, 1);
    assert_eq!(keys_of(&fourth), expected_keys);
    assert!(fourth.notified_system);
    assert_eq!(env.notifier.attempts().len(), 2);
    assert_eq!(env.notifier.attempts()[1].1, fourth.summary);
    assert_eq!(runtime.notifications().len(), 2);
    let newest = runtime.notifications()[0].clone();
    assert!(!newest.read);
    assert_eq!(newest.target, NavigationTarget::ReviewDue);
    assert_eq!(newest.title, "巡检发现 1 个新问题");
    assert_eq!(newest.body, fourth.summary);
    let events = runtime.poll_events();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, RuntimeEvent::NotificationAdded(n) if n.id == newest.id)),
        "{events:?}"
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, RuntimeEvent::PatrolCompleted(r) if r.id == fourth.id))
    );

    // Read-only proof around a run after our own edits: byte-identical vault.
    let before_fifth = env.vault_snapshot();
    let fifth = runtime.run_patrol_now().unwrap();
    assert_eq!(fifth.new_findings, 0);
    assert_eq!(
        env.vault_snapshot(),
        before_fifth,
        "patrol must not modify vault files"
    );
    assert_eq!(
        fs::read(env.vault.join(".note").join("config.toml")).unwrap(),
        vault_config_before,
        "patrol must not modify vault config"
    );
    runtime.shutdown();
}

#[test]
fn patrol_scope_switches_filter_findings_and_notifications() {
    let env = TestEnv::new();
    let alpha = add_review_due(&env, "Alpha");
    let beta = add_expired(&env, "Beta");
    let gamma = env.add_note("Gamma", "Broken [[Nowhere]] link.");
    let alpha_path = env.note.read_by_id(&alpha).unwrap().path;
    let beta_path = env.note.read_by_id(&beta).unwrap().path;
    let gamma_path = env.note.read_by_id(&gamma).unwrap().path;
    let mut runtime = env.runtime();

    let mut settings = runtime.settings().clone();
    settings.background.patrol.scope = PatrolScope {
        review_expired: true,
        link_structure: false,
        index_health: false,
    };
    runtime.update_settings(settings.clone()).unwrap();
    let run = runtime.run_patrol_now().unwrap();
    assert_eq!(
        keys_of(&run),
        vec![
            format!("expired:{beta_path}"),
            format!("review_due:{alpha_path}")
        ]
    );
    assert_eq!(run.new_findings, 2);
    assert!(!run.notified_system);
    assert!(
        env.notifier.attempts().is_empty(),
        "system notifications disabled by default"
    );
    assert_eq!(runtime.notifications().len(), 1);
    assert_eq!(runtime.notifications()[0].target, NavigationTarget::Expired);

    settings.background.patrol.scope = PatrolScope {
        review_expired: false,
        link_structure: true,
        index_health: false,
    };
    runtime.update_settings(settings.clone()).unwrap();
    let run = runtime.run_patrol_now().unwrap();
    assert_eq!(
        keys_of(&run),
        vec![format!("issue:broken_link:path:{gamma_path}")]
    );
    assert_eq!(run.new_findings, 1);
    assert_eq!(runtime.notifications().len(), 2);
    assert_eq!(
        runtime.notifications()[0].target,
        NavigationTarget::BrokenLink
    );

    settings.background.patrol.scope = PatrolScope {
        review_expired: false,
        link_structure: false,
        index_health: false,
    };
    runtime.update_settings(settings.clone()).unwrap();
    let run = runtime.run_patrol_now().unwrap();
    assert!(run.findings.is_empty());
    assert_eq!(run.total_findings, 0);
    assert_eq!(run.new_findings, 0);
    assert_eq!(run.summary, "巡检完成：未发现问题。");
    assert_eq!(runtime.notifications().len(), 2);

    // Re-enabling a scope after it was off treats its findings as new again
    // (keys of disabled scopes are not retained in the notified set).
    settings.background.patrol.scope = PatrolScope::default();
    runtime.update_settings(settings).unwrap();
    let run = runtime.run_patrol_now().unwrap();
    assert_eq!(run.total_findings, 3);
    assert_eq!(run.new_findings, 3);
    assert_eq!(runtime.notifications().len(), 3);
    assert_eq!(runtime.notifications().len(), 3);
}

#[test]
fn notification_policy_pause_titles_and_failure_handling() {
    let env = TestEnv::new();
    let _alpha = add_review_due(&env, "Alpha");
    let mut runtime = env.runtime();
    let mut settings = runtime.settings().clone();
    settings.background.system_notifications = true;
    runtime.update_settings(settings.clone()).unwrap();

    // Default: summary/count only, no note titles.
    let run1 = runtime.run_patrol_now().unwrap();
    assert_eq!(env.notifier.attempts().len(), 1);
    let body1 = env.notifier.attempts()[0].1.clone();
    assert_eq!(body1, run1.summary);
    assert!(!body1.contains("Alpha"), "{body1}");
    assert_eq!(runtime.notifications().len(), 1);
    assert_eq!(runtime.notifications()[0].body, run1.summary);
    assert!(!runtime.notifications()[0].body.contains("Alpha"));

    // include_titles_in_notifications=true includes titles of new findings.
    add_review_due(&env, "Epsilon");
    settings.background.include_titles_in_notifications = true;
    runtime.update_settings(settings.clone()).unwrap();
    let run2 = runtime.run_patrol_now().unwrap();
    assert_eq!(run2.new_findings, 1);
    assert_eq!(env.notifier.attempts().len(), 2);
    let body2 = env.notifier.attempts()[1].1.clone();
    assert!(body2.contains("Epsilon"), "{body2}");
    assert!(
        !body2.contains("Alpha"),
        "only new finding titles are included: {body2}"
    );
    assert!(body2.contains(&run2.summary), "{body2}");
    assert_eq!(runtime.notifications().len(), 2);
    assert!(runtime.notifications()[0].body.contains("Epsilon"));
    assert_eq!(
        runtime.notifications()[0].target,
        NavigationTarget::ReviewDue
    );

    // Paused: system notifications suppressed, in-app notification still recorded.
    runtime.set_notifications_paused(true).unwrap();
    add_review_due(&env, "Zeta");
    let run3 = runtime.run_patrol_now().unwrap();
    assert_eq!(run3.new_findings, 1);
    assert!(!run3.notified_system);
    assert_eq!(run3.system_notification_error, None);
    assert_eq!(
        env.notifier.attempts().len(),
        2,
        "paused system notification not attempted"
    );
    assert_eq!(runtime.notifications().len(), 3);
    assert!(runtime.notifications()[0].body.contains("Zeta"));
    assert!(!runtime.notifications()[0].read);

    // System and in-app notifications both off: nothing is recorded or sent.
    runtime.set_notifications_paused(false).unwrap();
    settings.background.system_notifications = false;
    settings.background.in_app_notifications = false;
    runtime.update_settings(settings.clone()).unwrap();
    add_review_due(&env, "Eta");
    let run4 = runtime.run_patrol_now().unwrap();
    assert_eq!(run4.new_findings, 1);
    assert!(!run4.notified_system);
    assert_eq!(run4.system_notification_error, None);
    assert_eq!(env.notifier.attempts().len(), 2);
    assert_eq!(runtime.notifications().len(), 3);

    // System notification failure is recorded on the run + event, does not
    // block the run, and dedupe is still persisted (next run is quiet).
    settings.background.system_notifications = true;
    settings.background.in_app_notifications = true;
    settings.background.include_titles_in_notifications = false;
    runtime.update_settings(settings.clone()).unwrap();
    env.notifier
        .set_failure(Some("simulated notification failure"));
    add_review_due(&env, "Theta");
    let run5 = runtime.run_patrol_now().unwrap();
    assert_eq!(run5.new_findings, 1);
    assert!(!run5.notified_system);
    assert_eq!(
        run5.system_notification_error.as_deref(),
        Some("simulated notification failure")
    );
    assert_eq!(env.notifier.attempts().len(), 3);
    let failed_body = env.notifier.attempts()[2].1.clone();
    assert!(
        !failed_body.contains("Theta"),
        "title must stay hidden by default: {failed_body}"
    );
    assert!(!runtime.notifications()[0].body.contains("Theta"));
    assert_eq!(runtime.notifications().len(), 4);
    let events = runtime.poll_events();
    assert!(
        events.iter().any(|event| matches!(event, RuntimeEvent::Error { source, message } if source == "notifier" && message.contains("simulated notification failure"))),
        "{events:?}"
    );
    assert!(
        events.iter().any(|event| matches!(event, RuntimeEvent::PatrolCompleted(r) if r.id == run5.id && r.system_notification_error.is_some())),
        "{events:?}"
    );

    env.notifier.set_failure(None);
    let run6 = runtime.run_patrol_now().unwrap();
    assert_eq!(run6.new_findings, 0);
    assert!(!run6.notified_system);
    assert_eq!(env.notifier.attempts().len(), 3);
    assert_eq!(runtime.notifications().len(), 4);

    // System-only notifications (in-app off) still deliver and do not add to
    // the in-app notification center.
    settings.background.in_app_notifications = false;
    runtime.update_settings(settings).unwrap();
    add_review_due(&env, "Iota");
    let run7 = runtime.run_patrol_now().unwrap();
    assert_eq!(run7.new_findings, 1);
    assert!(run7.notified_system);
    assert_eq!(env.notifier.attempts().len(), 4);
    assert_eq!(runtime.notifications().len(), 4);
    runtime.shutdown();
}

#[test]
fn patrol_state_persists_recent_notifications_and_read_flags() {
    let env = TestEnv::new();
    add_review_due(&env, "Alpha");
    let mut runtime = env.runtime();
    let run = runtime.run_patrol_now().unwrap();
    assert_eq!(runtime.notifications().len(), 1);
    let id = runtime.notifications()[0].id.clone();

    // mark read is persisted and idempotent; unknown ids are an error.
    runtime.mark_notification_read(&id).unwrap();
    assert!(runtime.notifications()[0].read);
    runtime.mark_notification_read(&id).unwrap();
    assert!(runtime.mark_notification_read("does-not-exist").is_err());
    let state_text = fs::read_to_string(env.paths.patrol_state_path()).unwrap();
    assert!(state_text.contains("\"read\": true"), "{state_text}");
    runtime.shutdown();

    // Restart: recent run, notifications and read flags come back from disk.
    let mut runtime2 = env.runtime();
    assert_eq!(
        runtime2.recent_patrol().map(|r| r.id.clone()),
        Some(run.id.clone())
    );
    assert_eq!(runtime2.notifications().len(), 1);
    assert!(runtime2.notifications()[0].read);
    assert_eq!(runtime2.notifications()[0].id, id);

    // Dedupe also survives restart: same finding is not notified again.
    let second = runtime2.run_patrol_now().unwrap();
    assert_eq!(second.new_findings, 0);
    assert_eq!(runtime2.notifications().len(), 1);
    assert_eq!(second.total_findings, 1);
    let events = runtime2.poll_events();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, RuntimeEvent::PatrolCompleted(r) if r.id == second.id))
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, RuntimeEvent::NotificationAdded(_)))
    );
    runtime2.shutdown();

    let mut runtime3 = env.runtime();
    assert_eq!(
        runtime3.recent_patrol().map(|r| r.id.clone()),
        Some(second.id.clone())
    );
    assert_eq!(runtime3.notifications().len(), 1);
    assert_eq!(runtime3.run_patrol_now().unwrap().new_findings, 0);
    let _: &InAppNotification = &runtime3.notifications()[0];
    runtime3.shutdown();
}

#[test]
fn index_health_scope_reports_unavailable_cache() {
    let env = TestEnv::new();
    // Sabotage only the cache path (outside the vault) so the index cannot be opened.
    let cache_file = env.cache.clone();
    fs::remove_dir_all(&cache_file).ok();
    fs::write(&cache_file, b"not a directory").expect("create cache blocker file");
    add_clean(&env, "Any");
    let mut runtime = env.runtime();
    let mut settings = runtime.settings().clone();
    settings.background.patrol.scope = PatrolScope {
        review_expired: false,
        link_structure: false,
        index_health: true,
    };
    runtime.update_settings(settings).unwrap();
    let run = runtime.run_patrol_now().unwrap();
    assert!(
        run.findings
            .iter()
            .any(|finding| finding.key == "index:unavailable"
                && finding.target == NavigationTarget::IndexIssue),
        "{:?}",
        run.findings
    );
    runtime.shutdown();
}

#[test]
fn scheduler_catches_up_missed_daily_run_once_with_real_thread() {
    let env = TestEnv::with_system_clock();
    let past = Utc::now().date_naive() - ChronoDuration::days(5);
    env.add_note_with("Scheduled review", "Body of scheduled review.", |input| {
        input.verified = true;
        input.verification_basis = Some("test verification".into());
        input.review_after = Some(past);
    });
    let mut runtime = env.runtime();
    let mut settings = runtime.settings().clone();
    settings.background.patrol.enabled = true;
    // 00:00 local today is always already due (the fresh schedule catches up once).
    settings.background.patrol.schedule = PatrolSchedule::Daily { hour: 0, minute: 0 };
    settings.background.system_notifications = false;
    settings.background.in_app_notifications = true;
    runtime.update_settings(settings).unwrap();

    let deadline = Instant::now() + Duration::from_secs(6);
    let mut seen_ids: BTreeSet<String> = BTreeSet::new();
    while Instant::now() < deadline {
        for event in runtime.poll_events() {
            if let RuntimeEvent::PatrolCompleted(run) = event {
                seen_ids.insert(run.id);
            }
        }
        if runtime.recent_patrol().is_some() && !seen_ids.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        !seen_ids.is_empty(),
        "scheduler should have run the missed patrol"
    );
    let first_id = runtime
        .recent_patrol()
        .expect("recent run recorded")
        .id
        .clone();
    assert!(seen_ids.contains(&first_id), "{seen_ids:?} vs {first_id}");
    let first_run = runtime.recent_patrol().unwrap().clone();
    assert_eq!(first_run.total_findings, 1, "{:?}", first_run.findings);
    assert_eq!(first_run.new_findings, 1);
    assert_eq!(runtime.notifications().len(), 1);
    assert_eq!(
        env.notifier.attempts().len(),
        0,
        "system notifications are disabled"
    );

    // No duplicate catch-up run follows while the day's slot is handled.
    let quiet_until = Instant::now() + Duration::from_millis(1600);
    while Instant::now() < quiet_until {
        for event in runtime.poll_events() {
            if let RuntimeEvent::PatrolCompleted(run) = event {
                seen_ids.insert(run.id);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        seen_ids.len(),
        1,
        "missed schedule must catch up only once: {seen_ids:?}"
    );
    assert_eq!(runtime.notifications().len(), 1);

    // While patrol is disabled, no scheduling occurs.
    let mut settings = runtime.settings().clone();
    settings.background.patrol.enabled = false;
    runtime.update_settings(settings).unwrap();
    runtime.shutdown();
}

#[test]
fn interval_schedule_does_not_fire_immediately_on_enable() {
    let env = TestEnv::with_system_clock();
    env.add_note("Any", "Body");
    let mut runtime = env.runtime();
    let mut settings = DesktopSettings::default();
    settings.background.patrol.enabled = true;
    settings.background.patrol.schedule = PatrolSchedule::Interval { minutes: 30 };
    settings.background.system_notifications = false;
    runtime.update_settings(settings).unwrap();

    std::thread::sleep(Duration::from_millis(1200));
    assert!(
        runtime.recent_patrol().is_none(),
        "interval schedule must not fire immediately"
    );
    assert_eq!(env.notifier.attempts().len(), 0);
    assert_eq!(runtime.notifications().len(), 0);
    // The scheduler anchors the interval baseline in persisted state.
    let state = fs::read_to_string(env.paths.patrol_state_path()).expect("state file written");
    assert!(
        state.contains("last_run_at"),
        "interval baseline persisted: {state}"
    );
    runtime.shutdown();
}

/// Drain `PatrolCompleted` events until `wanted` have arrived or the deadline
/// expires. Returns all completions seen.
fn collect_completed(
    runtime: &mut note_runtime::DesktopRuntime,
    wanted: usize,
    timeout: Duration,
) -> Vec<PatrolRun> {
    let deadline = Instant::now() + timeout;
    let mut completed = Vec::new();
    while Instant::now() < deadline && completed.len() < wanted {
        for event in runtime.poll_events() {
            if let RuntimeEvent::PatrolCompleted(run) = event {
                completed.push(run);
            }
        }
        if completed.len() < wanted {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    completed
}

#[test]
fn request_patrol_now_is_nonblocking_and_runs_when_patrol_disabled() {
    let env = TestEnv::new();
    let alpha = add_review_due(&env, "Alpha");
    let alpha_path = env.note.read_by_id(&alpha).unwrap().path;
    let mut runtime = env.runtime();
    assert!(
        !runtime.settings().background.patrol.enabled,
        "scheduled patrol is disabled by default"
    );
    let before = env.vault_snapshot();

    // The request only flags the always-running scheduler thread and wakes it;
    // it must not run doctor/notification/persistence on the calling thread.
    let started = Instant::now();
    runtime.request_patrol_now().unwrap();
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(250),
        "request_patrol_now must return without scanning, took {elapsed:?}"
    );
    // `recent_patrol()` is a mirror that is only refreshed by `poll_events` (or
    // a synchronous `run_patrol_now`), so it is still empty right after the
    // non-blocking request: the run has not been produced inline.
    assert!(
        runtime.recent_patrol().is_none(),
        "request_patrol_now must not execute patrol synchronously"
    );
    assert!(runtime.notifications().is_empty());

    // The result is delivered asynchronously through the scheduler thread and
    // only observed via poll_events.
    let completed = collect_completed(&mut runtime, 1, Duration::from_secs(8));
    assert_eq!(
        completed.len(),
        1,
        "scheduler executes the requested patrol"
    );
    let run = &completed[0];
    assert_eq!(run.total_findings, 1);
    assert_eq!(run.new_findings, 1);
    assert_eq!(keys_of(run), vec![format!("review_due:{alpha_path}")]);
    assert_eq!(
        runtime.recent_patrol().map(|recent| recent.id.clone()),
        Some(run.id.clone()),
        "poll_events refreshes the recent_patrol mirror"
    );
    assert_eq!(runtime.notifications().len(), 1);
    assert_eq!(
        runtime.notifications()[0].target,
        NavigationTarget::ReviewDue
    );
    assert_eq!(
        env.vault_snapshot(),
        before,
        "requested patrol must not modify vault bytes"
    );

    // One request produces one run: no follow-up completion while idle.
    std::thread::sleep(Duration::from_millis(600));
    for event in runtime.poll_events() {
        assert!(
            !matches!(event, RuntimeEvent::PatrolCompleted(_)),
            "one request must not trigger extra runs: {event:?}"
        );
    }

    runtime.shutdown();
    runtime.shutdown();
    assert!(
        runtime.request_patrol_now().is_err(),
        "requests after shutdown are rejected"
    );
}

#[test]
fn request_patrol_now_coalesces_bursts_and_serializes_requests_during_a_run() {
    let env = TestEnv::new();
    add_review_due(&env, "Alpha");
    let mut runtime = env.runtime();
    assert!(!runtime.settings().background.patrol.enabled);
    let before = env.vault_snapshot();

    // Hold the vault lock so the first requested run blocks inside doctor.
    // Requests arriving meanwhile must merge into one pending follow-up run;
    // all runs happen serially on the scheduler thread.
    let guard = env.note.lock().unwrap();
    runtime.request_patrol_now().unwrap();
    // Give the scheduler time to take the first request and block on the vault
    // lock (lock timeout is 5s, so it is still waiting when we release).
    std::thread::sleep(Duration::from_millis(300));
    for _ in 0..3 {
        runtime.request_patrol_now().unwrap();
    }
    drop(guard);

    let completed = collect_completed(&mut runtime, 2, Duration::from_secs(8));
    assert_eq!(
        completed.len(),
        2,
        "4 requests (1 running + 3 pending) collapse to 2 serialized runs: {completed:?}"
    );
    assert_ne!(completed[0].id, completed[1].id);
    for run in &completed {
        assert_eq!(run.total_findings, 1);
    }
    // Dedupe semantics unchanged: the first run notifies, the follow-up run
    // sees the same finding as already notified.
    assert_eq!(completed[0].new_findings, 1);
    assert_eq!(completed[1].new_findings, 0);
    assert_eq!(runtime.notifications().len(), 1);
    assert_eq!(
        runtime.recent_patrol().map(|recent| recent.id.clone()),
        Some(completed[1].id.clone())
    );

    // No further runs once the merged pending flag is consumed.
    std::thread::sleep(Duration::from_millis(700));
    for event in runtime.poll_events() {
        assert!(
            !matches!(event, RuntimeEvent::PatrolCompleted(_)),
            "coalesced requests must not trigger extra runs: {event:?}"
        );
    }
    assert_eq!(
        env.vault_snapshot(),
        before,
        "requested patrol must not modify vault bytes"
    );

    runtime.shutdown();
    assert!(runtime.request_patrol_now().is_err());
}

#[test]
fn requested_patrol_does_not_hang_shutdown_and_no_events_follow_shutdown() {
    let env = TestEnv::new();
    add_review_due(&env, "Alpha");
    let mut runtime = env.runtime();
    runtime.request_patrol_now().unwrap();

    // Shutdown joins the scheduler, waiting for an in-flight requested patrol
    // if one already started; it must not hang indefinitely.
    let started = Instant::now();
    runtime.shutdown();
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "shutdown waits for the in-flight patrol and returns; took {:?}",
        started.elapsed()
    );
    runtime.shutdown();
    assert!(runtime.request_patrol_now().is_err());
    assert!(runtime.request_patrol_now().is_err());

    // Drain whatever the request managed to finish before shutdown; the run
    // happened at most once and no new events appear after the join.
    let events = runtime.poll_events();
    let completed: Vec<&PatrolRun> = events
        .iter()
        .filter_map(|event| match event {
            RuntimeEvent::PatrolCompleted(run) => Some(run),
            _ => None,
        })
        .collect();
    assert!(completed.len() <= 1, "a single request runs at most once");
    for run in completed {
        assert_eq!(run.total_findings, 1);
    }
    std::thread::sleep(Duration::from_millis(600));
    assert!(
        runtime.poll_events().is_empty(),
        "no background event may be queued after shutdown joined all threads"
    );
}
