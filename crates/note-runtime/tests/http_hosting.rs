//! Real TCP integration tests for the hosted MCP HTTP service: start/stop,
//! bearer auth, read-only vs write mode, restart, failure rollback and port
//! release after `shutdown`.

mod common;

use std::net::TcpListener;
use std::time::Duration;

use common::*;
use note_runtime::{DesktopSettings, HttpRuntimeStatus, RuntimeEvent};
use serde_json::Value;

fn wait_for_event(
    runtime: &mut note_runtime::DesktopRuntime,
    mut predicate: impl FnMut(&RuntimeEvent) -> bool,
    timeout: Duration,
) -> Option<RuntimeEvent> {
    let start = std::time::Instant::now();
    loop {
        let events = runtime.poll_events();
        if let Some(event) = events.into_iter().find(|event| predicate(event)) {
            return Some(event);
        }
        if start.elapsed() >= timeout {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn http_serves_readonly_then_write_then_releases_port_on_disable_and_shutdown() {
    let env = TestEnv::new();
    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut runtime = env.runtime();

    let mut settings = http_enabled(port, "token-A", false);
    runtime.update_settings(settings.clone()).unwrap();
    let status = runtime.http_status();
    assert!(status.running, "{status:?}");
    assert_eq!(status.scheme.as_deref(), Some("http"));
    assert_eq!(status.bound_addr.as_deref(), Some(addr.as_str()));
    assert_eq!(status.error, None);
    assert!(
        wait_for_event(
            &mut runtime,
            |event| matches!(event, RuntimeEvent::HttpStatusChanged(s) if s.running && s.bound_addr.as_deref() == Some(addr.as_str())),
            Duration::from_secs(2),
        )
        .is_some(),
        "HttpStatusChanged(running) event expected"
    );

    // No token / wrong token: rejected before reaching tools.
    let payload = create_payload("HTTP note", "body from http");
    let (code, _) = post_mcp(&addr, None, &payload).unwrap();
    assert_eq!(code, 401);
    let (code, _) = post_mcp(&addr, Some("wrong-token"), &payload).unwrap();
    assert_eq!(code, 401);

    // Correct token while read-only: note_create is refused.
    let (code, body) = post_mcp(&addr, Some("token-A"), &payload).unwrap();
    assert_eq!(code, 200, "{body}");
    let response: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(response["result"]["isError"], true, "{response}");
    assert!(
        body.contains("READ_ONLY") || body.to_ascii_lowercase().contains("read-only"),
        "{body}"
    );
    let vault_text: String = env
        .vault_snapshot()
        .values()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !vault_text.contains("HTTP note"),
        "read-only must not create the note"
    );

    // Rotate the token and enable writes: same port must be re-bound and only
    // the new token accepted. This also exercises restart-on-launch-spec-change.
    settings.http.bearer_token = Some("token-B".into());
    settings.http.write_enabled = true;
    runtime.update_settings(settings.clone()).unwrap();
    let rotated = runtime.http_status();
    assert!(rotated.running, "{rotated:?}");
    assert_eq!(rotated.bound_addr.as_deref(), Some(addr.as_str()));
    assert_eq!(rotated.error, None);

    let (code, _) = post_mcp(&addr, Some("token-A"), &payload).unwrap();
    assert_eq!(code, 401, "old token rejected after rotation");
    let (code, body) = post_mcp(&addr, Some("token-B"), &payload).unwrap();
    assert_eq!(code, 200, "{body}");
    let response: Value = serde_json::from_str(&body).unwrap();
    assert_ne!(response["result"]["isError"], true, "{response}");
    let vault_text: String = env
        .vault_snapshot()
        .values()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        vault_text.contains("HTTP note"),
        "write-enabled create succeeds over HTTP"
    );
    assert!(vault_text.contains("body from http"));

    // UI-only changes do not stop the running server.
    let mut ui_only = settings.clone();
    ui_only.ui.graph_show_broken = false;
    runtime.update_settings(ui_only).unwrap();
    assert!(runtime.http_status().running);
    let (code, _) = post_mcp(&addr, Some("token-B"), &payload).unwrap();
    assert_eq!(code, 200);

    // Disabling stops the server, blocks until the port is released and emits
    // a status event.
    runtime.update_settings(DesktopSettings::default()).unwrap();
    assert_eq!(runtime.http_status(), HttpRuntimeStatus::stopped());
    assert_connection_refused(&addr);
    let probe = TcpListener::bind(&addr);
    assert!(probe.is_ok(), "port released after disable: {probe:?}");
    drop(probe);
    assert!(
        wait_for_event(
            &mut runtime,
            |event| matches!(event, RuntimeEvent::HttpStatusChanged(s) if !s.running && s.error.is_none()),
            Duration::from_secs(2),
        )
        .is_some()
    );

    // Re-enabling on the same port works after the release.
    runtime.update_settings(settings.clone()).unwrap();
    assert!(runtime.http_status().running);
    let (code, _) = post_mcp(&addr, Some("token-B"), &payload).unwrap();
    assert_eq!(code, 200);

    // Shutdown stops HTTP and is idempotent.
    runtime.shutdown();
    runtime.shutdown();
    assert_eq!(runtime.http_status(), HttpRuntimeStatus::stopped());
    assert_connection_refused(&addr);
    let probe = TcpListener::bind(&addr);
    assert!(probe.is_ok(), "port released after shutdown: {probe:?}");
    drop(probe);
}

#[test]
fn failed_restart_rolls_back_to_previous_running_server_and_settings() {
    let env = TestEnv::new();
    let port_a = free_port();
    let addr_a = format!("127.0.0.1:{port_a}");
    let settings_a = http_enabled(port_a, "token-A", false);
    let mut runtime = env.runtime();
    runtime.update_settings(settings_a.clone()).unwrap();
    let (code, _) = post_mcp(&addr_a, Some("token-A"), &create_payload("Before", "body")).unwrap();
    assert_eq!(code, 200);
    let _ = runtime.poll_events();

    // Keep port B occupied so the new settings cannot bind it.
    let blocker = TcpListener::bind("127.0.0.1:0").unwrap();
    let port_b = blocker.local_addr().unwrap().port();
    let mut bad = settings_a.clone();
    bad.http.port = port_b;
    bad.http.bearer_token = Some("token-B".into());
    bad.http.write_enabled = true;

    let err = runtime
        .update_settings(bad.clone())
        .unwrap_err()
        .to_string();
    assert!(err.contains("启动 HTTP 服务失败"), "{err}");
    assert!(
        !err.contains("token-B"),
        "error must not leak the token: {err}"
    );

    // Settings (memory + disk + http status) are exactly the old ones.
    assert_eq!(runtime.settings(), &settings_a);
    assert_eq!(env.settings_on_disk(), settings_a);
    let status = runtime.http_status();
    assert!(status.running, "{status:?}");
    assert_eq!(status.bound_addr.as_deref(), Some(addr_a.as_str()));
    assert_eq!(status.error, None);

    // The old token still works; the rejected token is unknown.
    let (code, _) = post_mcp(
        &addr_a,
        Some("token-A"),
        &create_payload("After rollback", "body"),
    )
    .unwrap();
    assert_eq!(code, 200);
    let (code, _) = post_mcp(
        &addr_a,
        Some("token-B"),
        &create_payload("After rollback", "body"),
    )
    .unwrap();
    assert_eq!(code, 401);

    // Events report the failure and the restored status.
    let events = runtime.poll_events();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, RuntimeEvent::Error { source, .. } if source == "http")),
        "{events:?}"
    );
    assert!(
        events.iter().any(|event| matches!(event, RuntimeEvent::HttpStatusChanged(s) if s.running && s.bound_addr.as_deref() == Some(addr_a.as_str()))),
        "{events:?}"
    );

    // Once the port is free, the same update succeeds and switches atomically.
    drop(blocker);
    runtime.update_settings(bad.clone()).unwrap();
    let status = runtime.http_status();
    assert!(status.running);
    assert_eq!(
        status.bound_addr.as_deref(),
        Some(format!("127.0.0.1:{port_b}").as_str())
    );
    assert_connection_refused(&addr_a);
    let gone = post_mcp(&addr_a, Some("token-A"), &create_payload("Gone", "body"));
    assert!(gone.is_err() || gone.unwrap().0 == 401);
    let addr_b = format!("127.0.0.1:{port_b}");
    let (code, _) = post_mcp(&addr_b, Some("token-A"), &create_payload("New", "body")).unwrap();
    assert_eq!(code, 401);
    let (code, body) = post_mcp(&addr_b, Some("token-B"), &create_payload("New", "body")).unwrap();
    assert_eq!(code, 200, "{body}");
    let response: Value = serde_json::from_str(&body).unwrap();
    assert_ne!(response["result"]["isError"], true, "{response}");
}

#[test]
fn failed_start_when_previously_disabled_keeps_old_settings_and_reports_error() {
    let env = TestEnv::new();
    let blocker = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = blocker.local_addr().unwrap().port();
    let mut runtime = env.runtime();
    let old = runtime.settings().clone();

    let bad = http_enabled(port, "token-F", false);
    let err = runtime
        .update_settings(bad.clone())
        .unwrap_err()
        .to_string();
    assert!(err.contains("启动 HTTP 服务失败"), "{err}");
    assert!(!err.contains("token-F"), "{err}");
    assert_eq!(runtime.settings(), &old);
    assert_eq!(env.settings_on_disk(), old);
    let status = runtime.http_status();
    assert!(!status.running);
    let error = status.error.clone().expect("readable error kept in status");
    assert!(error.contains("启动 HTTP 服务失败"), "{error}");
    assert!(!error.contains("token-F"), "{error}");
    let events = runtime.poll_events();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, RuntimeEvent::Error { source, .. } if source == "http")),
        "{events:?}"
    );
    assert!(
        events.iter().any(|event| matches!(event, RuntimeEvent::HttpStatusChanged(s) if !s.running && s.error.is_some())),
        "{events:?}"
    );

    // Retrying after the port is free succeeds.
    drop(blocker);
    runtime.update_settings(bad.clone()).unwrap();
    assert!(runtime.http_status().running);
    assert_eq!(runtime.http_status().error, None);
    let addr = format!("127.0.0.1:{port}");
    let (code, _) = post_mcp(&addr, Some("token-F"), &create_payload("Retry", "body")).unwrap();
    assert_eq!(code, 200);
}

#[test]
fn bad_tls_files_fail_without_leaking_token_or_leaving_listener() {
    let env = TestEnv::new();
    let port = free_port();
    let mut runtime = env.runtime();
    let token = "tls-secret-token-9999";
    let mut settings = http_enabled(port, token, false);
    settings.http.tls_cert_path = Some(
        env.dir
            .path()
            .join("missing-cert.pem")
            .to_string_lossy()
            .into_owned(),
    );
    settings.http.tls_key_path = Some(
        env.dir
            .path()
            .join("missing-key.pem")
            .to_string_lossy()
            .into_owned(),
    );
    let err = runtime.update_settings(settings).unwrap_err().to_string();
    assert!(!err.contains(token), "{err}");
    assert!(
        err.contains("TLS") || err.contains("启动 HTTP 服务失败"),
        "{err}"
    );
    assert_eq!(runtime.settings(), &DesktopSettings::default());
    assert_eq!(env.settings_on_disk(), DesktopSettings::default());
    let status = runtime.http_status();
    assert!(!status.running);
    let error = status.error.clone().expect("error recorded");
    assert!(!error.contains(token), "{error}");
    let addr = format!("127.0.0.1:{port}");
    assert_connection_refused(&addr);
    let probe = TcpListener::bind(&addr);
    assert!(
        probe.is_ok(),
        "failed TLS start must not leave a listener: {probe:?}"
    );
}
