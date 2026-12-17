mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{basic_create_input, test_env};
use note_core::ErrorCode;
use note_core::lock::VaultLock;
use note_core::path_safety::{
    format_markdown_destination, is_ignored_rel_path, normalize_note_rel_path, relative_link_path,
    slugify_title,
};
use note_core::platform::{atomic_move_no_replace, atomic_replace, remove_file_durable};
use tempfile::tempdir;

#[test]
fn note_paths_are_portable_and_confined_to_the_vault() {
    assert_eq!(
        normalize_note_rel_path("notes/hello.md").unwrap(),
        "notes/hello.md"
    );
    assert_eq!(
        normalize_note_rel_path("notes\\sub\\a.md").unwrap(),
        "notes/sub/a.md"
    );
    assert_eq!(
        normalize_note_rel_path("./notes//a.md").unwrap(),
        "notes/a.md"
    );
    assert_eq!(
        normalize_note_rel_path("notes/中文 标题.md").unwrap(),
        "notes/中文 标题.md"
    );
    for unsafe_path in [
        "../a.md",
        "notes/../../a.md",
        "/etc/a.md",
        "C:\\vault\\a.md",
        "C:a.md",
        ".note/config.md",
        "notes/.hidden.md",
        "notes/a.txt",
        "notes/",
        "",
        "notes/CON.md",
        "notes/nul.md",
        "notes/a:b.md",
        "notes/a?.md",
        "notes/a.md.",
        "notes/a.md ",
    ] {
        assert!(
            normalize_note_rel_path(unsafe_path).is_err(),
            "must reject {unsafe_path:?}"
        );
    }
    let traversal = normalize_note_rel_path("../secret.md").unwrap_err();
    assert_eq!(traversal.code, ErrorCode::PathOutsideVault);
    let absolute = normalize_note_rel_path("/etc/passwd.md").unwrap_err();
    assert_eq!(absolute.code, ErrorCode::PathOutsideVault);

    assert_eq!(
        slugify_title("Rsync 故障排查 / Guide"),
        "rsync-故障排查-guide"
    );
    assert_eq!(slugify_title("!!!"), "note");
    assert_eq!(slugify_title("CON"), "con-note");
    assert_eq!(relative_link_path("notes/a.md", "notes/b.md"), "b.md");
    assert_eq!(
        relative_link_path("notes/a.md", "archive/b.md"),
        "../archive/b.md"
    );
    assert_eq!(relative_link_path("a.md", "notes/b.md"), "notes/b.md");
    assert_eq!(
        relative_link_path("notes/sub/a.md", "notes/b.md"),
        "../b.md"
    );
    assert_eq!(
        format_markdown_destination("b.md", Some("heading-one")),
        "b.md#heading-one"
    );
    assert_eq!(
        format_markdown_destination("my note.md", None),
        "<my note.md>"
    );
    assert_eq!(
        format_markdown_destination("b.md", Some("Heading One")),
        "<b.md#Heading One>"
    );
    assert!(is_ignored_rel_path(".note/config.md", &[]));
    assert!(is_ignored_rel_path("notes/.hidden.md", &[]));
    assert!(is_ignored_rel_path("templates/x.md", &["templates".into()]));
    assert!(!is_ignored_rel_path(
        "notes/templates-x.md",
        &["templates".into()]
    ));
    assert!(is_ignored_rel_path(
        "notes/draft/a.md",
        &["notes/draft".into()]
    ));
}

#[cfg(windows)]
fn make_directory_link(link: &Path, target: &Path) {
    let status = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("run mklink /J");
    assert!(
        status.success(),
        "could not create Windows directory junction"
    );
}

#[cfg(unix)]
fn make_directory_link(link: &Path, target: &Path) {
    std::os::unix::fs::symlink(target, link).expect("create symlink");
}

#[cfg(windows)]
fn remove_directory_link(link: &Path) {
    let _ = fs::remove_dir(link);
}

#[cfg(unix)]
fn remove_directory_link(link: &Path) {
    let _ = fs::remove_file(link);
}

#[test]
fn note_creation_and_reading_reject_linked_vault_directories() {
    let env = test_env("UTC");
    let outside = env._temp.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    // Replace the empty notes/ directory with a link to an outside directory.
    fs::remove_dir(env.vault.join("notes")).unwrap();
    make_directory_link(&env.vault.join("notes"), &outside);

    let default_create = env
        .note
        .create(
            basic_create_input("Escape Probe", "must stay in vault"),
            note_core::model::Actor::Ai,
        )
        .unwrap_err();
    assert_eq!(default_create.code, ErrorCode::PathOutsideVault);
    assert!(!outside.join("escape-probe.md").exists());

    let explicit_create = env
        .note
        .create(
            note_core::model::CreateInput {
                path: Some("notes/explicit.md".into()),
                ..basic_create_input("Explicit", "must stay in vault")
            },
            note_core::model::Actor::Ai,
        )
        .unwrap_err();
    assert_eq!(explicit_create.code, ErrorCode::PathOutsideVault);
    assert!(!outside.join("explicit.md").exists());

    // A pre-existing outside Markdown file reachable through the linked
    // directory must not be readable by a vault-relative note path or scanned.
    fs::write(outside.join("victim.md"), "outside secret token").unwrap();
    let read_error = env.note.read_by_path("notes/victim.md").unwrap_err();
    assert_eq!(read_error.code, ErrorCode::PathOutsideVault);
    let graph = env.note.graph().unwrap();
    assert!(
        !graph.nodes.iter().any(|node| node.path.contains("victim")),
        "linked directory content must not enter the index"
    );
    remove_directory_link(&env.vault.join("notes"));
}

#[test]
fn atomic_replace_creates_replaces_and_leaves_no_temp_files() {
    let temp = tempdir().unwrap();
    let dir = temp.path().join("nested").join("dir");
    let target = dir.join("note.md");
    atomic_replace(&target, b"first").unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"first");
    for index in 0..12 {
        let content = format!("revision {index} 中文\r\n");
        atomic_replace(&target, content.as_bytes()).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), content);
    }
    let leftovers: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".note-tmp-"))
        .collect();
    assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");
}

#[test]
fn atomic_move_does_not_overwrite_and_durable_delete_removes() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("source.md");
    let target = temp.path().join("nested").join("target.md");
    atomic_replace(&source, b"source-bytes").unwrap();
    atomic_move_no_replace(&source, &target).unwrap();
    assert!(!source.exists());
    assert_eq!(fs::read(&target).unwrap(), b"source-bytes");
    atomic_replace(&source, b"new-source").unwrap();
    let err = atomic_move_no_replace(&source, &target).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
    assert!(source.exists());
    assert_eq!(fs::read(&target).unwrap(), b"source-bytes");
    remove_file_durable(&target).unwrap();
    assert!(!target.exists());
    assert!(remove_file_durable(&target).is_err());
}

fn create_lock_dir(root: &Path) {
    fs::create_dir_all(root.join(".note").join("locks")).unwrap();
}

#[test]
fn lock_times_out_for_a_second_thread_in_the_same_process() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("vault");
    create_lock_dir(&root);
    let held = VaultLock::acquire(&root, 1_000).unwrap();
    let root_for_thread = root.clone();
    let handle = std::thread::spawn(move || {
        let started = Instant::now();
        let code = match VaultLock::acquire(&root_for_thread, 120) {
            Ok(_) => None,
            Err(err) => Some(err.code),
        };
        (code, started.elapsed())
    });
    let (code, elapsed) = handle.join().unwrap();
    assert_eq!(code, Some(ErrorCode::Busy));
    assert!(elapsed >= Duration::from_millis(100), "elapsed {elapsed:?}");
    drop(held);
    let _reacquired = VaultLock::acquire(&root, 500).unwrap();
}

/// Child half of the cross-process test. Does nothing unless the parent sets
/// the environment variables; runs as an exact test filter in a child process.
#[test]
fn child_lock_holder() {
    let Ok(root) = std::env::var("NOTE_TEST_LOCK_CHILD_ROOT") else {
        return;
    };
    let ready = std::env::var("NOTE_TEST_LOCK_READY").expect("ready path");
    let release = std::env::var("NOTE_TEST_LOCK_RELEASE").expect("release path");
    let _guard = VaultLock::acquire(Path::new(&root), 3_000).expect("child should acquire lock");
    fs::write(&ready, b"ready").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !Path::new(&release).exists() {
        if Instant::now() >= deadline {
            panic!("parent did not signal lock release within 10s");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    // Explicit unlock happens in Drop before the child exits.
}

#[test]
fn lock_contention_across_processes_returns_busy_then_recovers() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("vault");
    create_lock_dir(&root);
    let ready = temp.path().join("ready");
    let release = temp.path().join("release");
    let exe = std::env::current_exe().unwrap();
    let mut child = Command::new(exe)
        .arg("--exact")
        .arg("child_lock_holder")
        .arg("--nocapture")
        .env("NOTE_TEST_LOCK_CHILD_ROOT", &root)
        .env("NOTE_TEST_LOCK_READY", &ready)
        .env("NOTE_TEST_LOCK_RELEASE", &release)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn child test process");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready.exists() {
        if let Some(status) = child.try_wait().unwrap() {
            let output = child.wait_with_output().unwrap();
            panic!(
                "child exited before acquiring lock: {status:?}; stderr={}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("child did not become ready");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let started = Instant::now();
    let err = match VaultLock::acquire(&root, 180) {
        Ok(_) => panic!("child process still holds the lock; parent must time out"),
        Err(err) => err,
    };
    assert_eq!(err.code, ErrorCode::Busy);
    assert!(started.elapsed() >= Duration::from_millis(150));
    fs::write(&release, b"release").unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "child holder failed: {status:?}");
    // After the child exits, the OS releases its advisory lock.
    let _guard = VaultLock::acquire(&root, 2_000).expect("lock available after child exit");
}
