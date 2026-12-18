//! Runtime-facade tests for local settings persistence, atomic updates,
//! autostart transitions and shutdown.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::*;
use note_runtime::settings::PatrolSchedule;
use note_runtime::{
    DesktopRuntime, DesktopSettings, HttpRuntimeStatus, RuntimeEvent, RuntimePaths,
};

#[test]
fn settings_update_persists_token_only_in_config_dir_and_reloads() {
    let env = TestEnv::new();
    let mut runtime = env.runtime();
    let before = env.vault_snapshot();
    let token = "runtime-test-token-0123456789";

    let mut next = runtime.settings().clone();
    next.http.bearer_token = Some(token.to_string());
    next.http.port = 8123;
    next.ui.graph_layout = "grid".into();
    next.ui.graph_tag_filter = "rust".into();
    next.background.patrol.schedule = PatrolSchedule::Interval { minutes: 15 };
    next.background.tray_resident = true;

    let applied = runtime.update_settings(next.clone()).unwrap();
    assert_eq!(applied, next);
    assert_eq!(runtime.settings(), &next);
    assert!(
        !format!("{:?}", runtime.settings()).contains(token),
        "Debug output of runtime settings must redact the bearer token"
    );
    assert!(runtime.is_background_required());

    let text = fs::read_to_string(env.config_file()).unwrap();
    assert!(text.contains(token), "token saved in local config");
    assert!(text.contains("graph_layout = \"grid\""), "{text}");
    assert!(text.contains("minutes = 15"), "{text}");

    // The vault (including its .note/config.toml and lock dirs) is untouched.
    assert_eq!(env.vault_snapshot(), before);
    let vault_config = fs::read_to_string(env.vault.join(".note").join("config.toml")).unwrap();
    assert!(!vault_config.contains(token));
    assert!(!vault_config.contains("desktop"));
    for (name, bytes) in &before {
        assert!(
            !String::from_utf8_lossy(bytes).contains(token),
            "token leaked into vault file {name}"
        );
    }

    runtime.shutdown();
    let runtime2 = env.runtime();
    assert_eq!(runtime2.settings(), &next);
    assert_eq!(
        runtime2.paths().config_dir,
        RuntimePaths::custom(env.paths.config_dir.clone()).config_dir
    );
}

#[test]
fn unknown_settings_fields_are_preserved_by_runtime_updates() {
    let env = TestEnv::new();
    fs::create_dir_all(&env.paths.config_dir).unwrap();
    fs::write(
        env.config_file(),
        "future_top = \"keep-top\"\n\n[http]\nenabled = false\nfuture_http_key = \"kept\"\n\n[background.patrol]\nfuture_patrol = [1, 2]\n\n[future_section]\nanswer = 42\n",
    )
    .unwrap();

    let mut runtime = env.runtime();
    assert!(!runtime.settings().http.enabled);
    let mut next = runtime.settings().clone();
    next.ui.graph_layout = "grid".into();
    next.http.bearer_token = Some("abc-token".into());
    next.background.patrol.enabled = false;
    runtime.update_settings(next.clone()).unwrap();

    let text = fs::read_to_string(env.config_file()).unwrap();
    assert!(text.contains("future_top = \"keep-top\""), "{text}");
    assert!(text.contains("future_http_key = \"kept\""), "{text}");
    assert!(text.contains("future_patrol = [\n"), "{text}");
    assert!(text.contains("[future_section]"), "{text}");
    assert!(text.contains("answer = 42"), "{text}");
    assert!(text.contains("graph_layout = \"grid\""), "{text}");

    let reloaded = DesktopRuntime::with_backends(
        env.note.clone(),
        env.paths.clone(),
        env.notifier.clone(),
        env.autostart.clone(),
    )
    .unwrap();
    assert_eq!(reloaded.settings(), &next);
}

#[test]
fn invalid_settings_are_rejected_before_any_side_effect() {
    let env = TestEnv::new();
    let mut runtime = env.runtime();
    let old = runtime.settings().clone();

    // Enabled HTTP without token.
    let mut bad = old.clone();
    bad.http.enabled = true;
    bad.background.autostart = true;
    let err = runtime.update_settings(bad).unwrap_err().to_string();
    assert!(err.contains("bearer_token"), "{err}");
    assert_eq!(runtime.settings(), &old);
    assert!(!env.config_file().exists(), "nothing persisted");
    assert!(env.autostart.calls().is_empty(), "autostart not applied");
    assert!(!runtime.http_status().running);
    assert_eq!(runtime.http_status().error, None);

    // Invalid schedule.
    let mut bad = old.clone();
    bad.background.autostart = true;
    bad.background.patrol.schedule = PatrolSchedule::Interval { minutes: 0 };
    let err = runtime.update_settings(bad).unwrap_err().to_string();
    assert!(err.contains("minutes"), "{err}");
    assert_eq!(runtime.settings(), &old);
    assert!(env.autostart.calls().is_empty());

    // Invalid daily time.
    let mut bad = old.clone();
    bad.background.patrol.schedule = PatrolSchedule::Daily {
        hour: 24,
        minute: 0,
    };
    assert!(runtime.update_settings(bad).is_err());
    assert_eq!(runtime.settings(), &old);

    // Port zero.
    let mut bad = old.clone();
    bad.http.port = 0;
    assert!(runtime.update_settings(bad).is_err());

    // Token never appears in errors.
    let mut bad = old.clone();
    bad.http.enabled = true;
    bad.http.bearer_token = Some("secret-token-not-in-error".into());
    bad.http.bind_addr = "0.0.0.0".into();
    let err = runtime.update_settings(bad).unwrap_err().to_string();
    assert!(!err.contains("secret-token-not-in-error"), "{err}");
    assert!(err.contains("TLS"), "{err}");
    assert_eq!(runtime.settings(), &old);
    assert!(!env.config_file().exists());
}

#[test]
fn autostart_is_applied_only_on_value_change_and_persisted() {
    let env = TestEnv::new();
    let mut runtime = env.runtime();
    // Default autostart=false must not touch login items at start-up.
    assert!(env.autostart.calls().is_empty());

    let mut next = runtime.settings().clone();
    next.background.autostart = true;
    runtime.update_settings(next.clone()).unwrap();
    assert_eq!(env.autostart.calls(), vec![true]);
    assert!(env.autostart.is_enabled());
    assert!(runtime.settings().background.autostart);

    // Unrelated changes must not re-apply autostart.
    let mut again = next.clone();
    again.ui.graph_show_isolated = false;
    runtime.update_settings(again.clone()).unwrap();
    assert_eq!(env.autostart.calls(), vec![true]);

    // Disabling applies once.
    let mut off = again.clone();
    off.background.autostart = false;
    runtime.update_settings(off.clone()).unwrap();
    assert_eq!(env.autostart.calls(), vec![true, false]);
    assert!(!env.autostart.is_enabled());

    // Persisted across restart.
    runtime.shutdown();
    let mut restart_calls_before = env.autostart.calls();
    runtime = env.runtime();
    assert_eq!(env.autostart.calls(), restart_calls_before);
    assert!(!runtime.settings().background.autostart);

    // Turning it on again and restarting repairs/re-applies the login item.
    runtime.update_settings(next.clone()).unwrap();
    runtime.shutdown();
    restart_calls_before = env.autostart.calls();
    let runtime2 = env.runtime();
    let mut expected = restart_calls_before;
    expected.push(true);
    assert_eq!(env.autostart.calls(), expected);
    assert!(runtime2.settings().background.autostart);
}

#[test]
fn autostart_failure_keeps_old_settings_and_reports_error() {
    let env = TestEnv::new();
    let mut runtime = env.runtime();
    let old = runtime.settings().clone();

    env.autostart
        .set_failure(Some("simulated registry failure"));
    let mut next = old.clone();
    next.background.autostart = true;
    let err = runtime.update_settings(next).unwrap_err().to_string();
    assert!(err.contains("simulated registry failure"), "{err}");
    assert_eq!(runtime.settings(), &old);
    assert!(!env.config_file().exists());
    assert_eq!(env.autostart.calls(), vec![true]);

    // Rollback of a later failure also reverts an autostart change that did succeed.
    env.autostart.set_failure(None);
    env.autostart.clear_calls();
    let mut next = old.clone();
    next.background.autostart = true;
    next.http.enabled = true;
    next.http.bearer_token = Some("token-1".into());
    next.http.tls_cert_path = Some("missing-cert.pem".into());
    next.http.tls_key_path = Some("missing-key.pem".into());
    let err = runtime.update_settings(next).unwrap_err().to_string();
    assert!(err.contains("TLS") || err.contains("HTTP"), "{err}");
    assert_eq!(runtime.settings(), &old);
    assert!(!runtime.settings().background.autostart);
    // Applied true, then rolled back to false.
    assert_eq!(env.autostart.calls(), vec![true, false]);
    assert!(!env.autostart.is_enabled());
    // Persisted settings were rolled back to old values too.
    let on_disk: toml::Table =
        toml::from_str(&fs::read_to_string(env.config_file()).unwrap()).unwrap();
    assert_eq!(on_disk["background"]["autostart"].as_bool(), Some(false));
    assert_eq!(on_disk["http"]["enabled"].as_bool(), Some(false));
}

#[test]
fn startup_with_autostart_enabled_reapplies_and_reports_failure_as_event() {
    let env = TestEnv::new();
    fs::create_dir_all(&env.paths.config_dir).unwrap();
    fs::write(env.config_file(), "[background]\nautostart = true\n").unwrap();
    env.autostart
        .set_failure(Some("simulated autostart failure"));
    let mut runtime = env.runtime();
    let events = runtime.poll_events();
    assert!(
        events.iter().any(|event| matches!(event, RuntimeEvent::Error { source, message } if source == "autostart" && message.contains("simulated autostart failure"))),
        "{events:?}"
    );
    assert!(runtime.settings().background.autostart);
    assert_eq!(env.autostart.calls(), vec![true]);

    runtime.shutdown();
    env.autostart.set_failure(None);
    env.autostart.clear_calls();
    let runtime2 = env.runtime();
    assert_eq!(env.autostart.calls(), vec![true]);
    assert!(env.autostart.is_enabled());
    assert!(runtime2.settings().background.autostart);
}

#[test]
fn pause_toggle_persists_and_reloads() {
    let env = TestEnv::new();
    let mut runtime = env.runtime();
    assert!(!runtime.settings().background.patrol.notifications_paused);
    runtime.set_notifications_paused(true).unwrap();
    assert!(runtime.settings().background.patrol.notifications_paused);
    runtime.set_notifications_paused(true).unwrap(); // idempotent, no error
    let text = fs::read_to_string(env.config_file()).unwrap();
    assert!(text.contains("notifications_paused = true"), "{text}");
    runtime.shutdown();

    let mut runtime2 = env.runtime();
    assert!(runtime2.settings().background.patrol.notifications_paused);
    runtime2.set_notifications_paused(false).unwrap();
    assert!(!runtime2.settings().background.patrol.notifications_paused);
    assert!(
        fs::read_to_string(env.config_file())
            .unwrap()
            .contains("notifications_paused = false")
    );
}

#[test]
fn settings_write_failure_rolls_back_autostart_and_keeps_runtime_consistent() {
    let env = TestEnv::new();
    let mut runtime = env.runtime();
    let mut initial = runtime.settings().clone();
    initial.ui.graph_layout = "grid".into();
    runtime.update_settings(initial).unwrap();
    let old = runtime.settings().clone();

    // Replace the config directory with a regular file so persistence fails.
    let backup = env.dir.path().join("config-backup");
    fs::rename(&env.paths.config_dir, &backup).unwrap();
    fs::write(&env.paths.config_dir, b"not a directory").unwrap();

    let mut next = old.clone();
    next.ui.graph_layout = "circle".into();
    next.background.autostart = true;
    let err = runtime.update_settings(next).unwrap_err().to_string();
    assert!(err.contains("写入本机配置文件失败"), "{err}");
    assert_eq!(runtime.settings(), &old);
    assert_eq!(runtime.settings().ui.graph_layout, "grid");
    assert!(!runtime.settings().background.autostart);
    assert_eq!(env.autostart.calls(), vec![true, false]);
    assert!(!env.autostart.is_enabled());
}

#[test]
fn background_required_flag_follows_settings() {
    let env = TestEnv::new();
    let mut runtime = env.runtime();
    assert!(!runtime.is_background_required());

    let mut next = runtime.settings().clone();
    next.background.tray_resident = true;
    runtime.update_settings(next.clone()).unwrap();
    assert!(runtime.is_background_required());

    next.background.tray_resident = false;
    next.background.patrol.enabled = true;
    runtime.update_settings(next.clone()).unwrap();
    assert!(runtime.is_background_required());

    next.background.patrol.enabled = false;
    next.background.autostart = true;
    runtime.update_settings(next.clone()).unwrap();
    assert!(runtime.is_background_required());

    next.background.autostart = false;
    let port = free_port();
    next.http = note_runtime::HttpSettings {
        enabled: true,
        port,
        bearer_token: Some("token-bg".into()),
        ..Default::default()
    };
    runtime.update_settings(next.clone()).unwrap();
    assert!(runtime.is_background_required());
    runtime.update_settings(DesktopSettings::default()).unwrap();
    assert!(!runtime.is_background_required());
}

#[test]
fn new_with_default_settings_starts_and_stops_without_registering_autostart() {
    let env = TestEnv::new();
    let config_dir = env.dir.path().join("config-via-new");
    let paths = RuntimePaths::custom(config_dir.clone());
    // The real `new` constructor is safe here: default autostart=false means no
    // login item is registered (only the backend object is constructed).
    let mut runtime = DesktopRuntime::new(env.note.clone(), paths).unwrap();
    assert_eq!(runtime.settings(), &DesktopSettings::default());
    assert_eq!(runtime.http_status(), HttpRuntimeStatus::stopped());
    assert!(!runtime.is_background_required());
    assert!(runtime.poll_events().is_empty());
    runtime.shutdown();
    runtime.shutdown();
    // No config files are written just by starting/stopping with defaults.
    assert!(!config_dir.exists());
    // The environment's fake autostart backend was never involved.
    assert!(env.autostart.calls().is_empty());
}

#[test]
fn shutdown_stops_scheduler_watcher_and_is_idempotent() {
    let env = TestEnv::new();
    let mut runtime = env.runtime();
    runtime.shutdown();
    runtime.shutdown();
    assert!(
        runtime
            .poll_events()
            .iter()
            .all(|event| !matches!(event, RuntimeEvent::VaultChanged))
    );
    // Updating settings after shutdown is rejected rather than silently lost.
    assert!(runtime.update_settings(DesktopSettings::default()).is_err());
    assert!(runtime.set_notifications_paused(true).is_err());
    assert!(runtime.run_patrol_now().is_err());
    assert!(runtime.poll_events().is_empty());
}

#[test]
fn real_autostart_backend_registers_absolute_runtime_paths_and_same_cache() {
    let env = TestEnv::new();
    let backend = note_runtime::autostart::SystemAutostart::for_note_runtime(&env.note, &env.paths)
        .expect("real autostart backend spec builds for test vault");
    let spec = backend.spec();
    assert_eq!(spec.app_name, "note");
    assert_eq!(spec.executable, std::env::current_exe().unwrap());
    assert_eq!(
        spec.args,
        vec![
            "--hidden".to_string(),
            "--vault".to_string(),
            env.note.vault_root.to_string_lossy().into_owned(),
            "--cache-dir".to_string(),
            env.cache.to_string_lossy().into_owned(),
            "--config-dir".to_string(),
            env.paths.config_dir.to_string_lossy().into_owned(),
        ],
        "login autostart must reopen the same vault, cache root and config dir"
    );
    for index in [2, 4, 6] {
        assert!(
            Path::new(&spec.args[index]).is_absolute(),
            "autostart argument must be absolute: {}",
            spec.args[index]
        );
    }
    assert_eq!(PathBuf::from(&spec.args[2]), env.note.vault_root);
    assert_eq!(PathBuf::from(&spec.args[6]), env.paths.config_dir);

    // `--cache-dir` is the cache *root* accepted by note-desktop
    // (`NoteService::open_system(vault, Some(cache_root))`): reopening with the
    // registered value must yield exactly the same final per-vault cache dir,
    // not a doubly nested one.
    let cache_arg = PathBuf::from(&spec.args[4]);
    assert_eq!(cache_arg, env.cache);
    let reopened = note_core::NoteService::open(
        &env.note.vault_root,
        Some(cache_arg),
        Arc::new(note_core::clock::SystemClock),
    )
    .expect("reopen with registered cache root");
    assert_eq!(
        reopened.cache_dir, env.note.cache_dir,
        "registered --cache-dir must resolve to the same cache directory"
    );
    assert_eq!(reopened.vault_root, env.note.vault_root);

    // The generated command carries only paths/flags, never credentials.
    let command = spec.windows_run_command();
    let lower = command.to_ascii_lowercase();
    assert!(!lower.contains("token"), "{command}");
    assert!(!lower.contains("bearer"), "{command}");
}

#[test]
fn autostart_spec_quotes_spaced_absolute_paths_and_never_contains_bearer_token() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault with space");
    let cache = dir.path().join("cache root with space");
    let config = dir.path().join("config dir with space");
    note_core::NoteService::init(&vault, Some("UTC".to_string()), Some(cache.clone()))
        .expect("init spaced vault");
    let note = note_core::NoteService::open(
        &vault,
        Some(cache.clone()),
        Arc::new(note_core::clock::SystemClock),
    )
    .expect("open spaced vault");
    let paths = RuntimePaths::custom(config.clone());

    // Fake backends only: no real login item is registered or modified. The
    // token lives in local settings as usual.
    let mut runtime = DesktopRuntime::with_backends(
        note.clone(),
        paths.clone(),
        FakeNotifier::new(),
        FakeAutostart::new(),
    )
    .unwrap();
    let secret = "autostart-must-not-contain-this-bearer-token";
    let mut settings = runtime.settings().clone();
    settings.http.bearer_token = Some(secret.to_string());
    runtime.update_settings(settings).unwrap();

    let backend =
        note_runtime::autostart::SystemAutostart::for_note_runtime(runtime.note(), runtime.paths())
            .unwrap();
    let spec = backend.spec();
    let vault_arg = spec.args[2].clone();
    let cache_arg = spec.args[4].clone();
    let config_arg = spec.args[6].clone();
    assert_eq!(PathBuf::from(&vault_arg), note.vault_root);
    assert_eq!(PathBuf::from(&cache_arg), cache);
    assert_eq!(PathBuf::from(&config_arg), config);
    for arg in [&vault_arg, &cache_arg, &config_arg] {
        assert!(Path::new(arg).is_absolute(), "not absolute: {arg}");
    }
    assert!(
        vault_arg.contains(' '),
        "fixture must exercise quoting: {vault_arg}"
    );

    let command = spec.windows_run_command();
    assert!(
        command.contains(&format!("--vault \"{vault_arg}\"")),
        "{command}"
    );
    assert!(
        command.contains(&format!("--cache-dir \"{cache_arg}\"")),
        "{command}"
    );
    assert!(
        command.contains(&format!("--config-dir \"{config_arg}\"")),
        "{command}"
    );
    assert!(
        !command.contains(secret),
        "bearer token leaked into autostart command"
    );
    let lower = command.to_ascii_lowercase();
    assert!(!lower.contains("token"), "{command}");
    assert!(!lower.contains("bearer"), "{command}");
    // Other platform launch contents also carry the runtime paths but no secret.
    for content in [spec.linux_desktop_entry(), spec.macos_launch_agent_plist()] {
        assert!(content.contains("--vault"));
        assert!(content.contains("--cache-dir"));
        assert!(content.contains("--config-dir"));
        assert!(!content.contains(secret));
    }
    runtime.shutdown();
}
