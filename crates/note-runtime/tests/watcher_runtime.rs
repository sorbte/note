//! Facade-level watcher test: `RuntimeEvent::VaultChanged` is debounced,
//! `.note` internals are ignored, and shutdown stops delivery.

mod common;

use std::fs;
use std::time::{Duration, Instant};

use common::*;
use note_runtime::RuntimeEvent;

#[test]
fn runtime_publishes_one_debounced_vault_changed_and_ignores_internal_writes() {
    let env = TestEnv::new();
    let mut runtime = env.runtime();
    // Let any start-up noise settle, then drain.
    std::thread::sleep(Duration::from_millis(150));
    let _ = runtime.poll_events();

    // `.note` internals (lock/state/config style writes) are ignored.
    let scratch = env.vault.join(".note").join("scratch-runtime-test.json");
    fs::write(&scratch, b"{}").unwrap();
    let quiet_until = Instant::now() + Duration::from_millis(900);
    while Instant::now() < quiet_until {
        for event in runtime.poll_events() {
            assert!(
                !matches!(event, RuntimeEvent::VaultChanged),
                "internal .note write must not emit VaultChanged: {event:?}"
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    // A burst of note writes is merged into a single VaultChanged.
    let notes_dir = env.vault.join("notes");
    let watched = notes_dir.join("external-edit.md");
    for index in 0..5 {
        fs::write(&watched, format!("# external edit {index}\n")).unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    let deadline = Instant::now() + Duration::from_secs(6);
    let mut changes = 0;
    while Instant::now() < deadline && changes == 0 {
        for event in runtime.poll_events() {
            if matches!(event, RuntimeEvent::VaultChanged) {
                changes += 1;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(changes, 1, "first debounced VaultChanged arrives");

    std::thread::sleep(Duration::from_millis(800));
    for event in runtime.poll_events() {
        if matches!(event, RuntimeEvent::VaultChanged) {
            changes += 1;
        }
    }
    assert_eq!(changes, 1, "burst of writes is merged into one event");

    runtime.shutdown();
    fs::write(notes_dir.join("after-shutdown.md"), b"# after shutdown\n").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let events = runtime.poll_events();
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, RuntimeEvent::VaultChanged)),
        "stopped runtime must not emit VaultChanged: {events:?}"
    );
}
