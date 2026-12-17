#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use note_core::NoteService;
use note_core::clock::Clock;
use note_core::model::CreateInput;
use tempfile::TempDir;

/// Test clock whose current instant can be moved forward between operations.
#[derive(Debug, Clone)]
pub struct MutableClock {
    instant: Arc<Mutex<DateTime<Utc>>>,
}

impl MutableClock {
    pub fn new(rfc3339: &str) -> Self {
        let parsed = DateTime::parse_from_rfc3339(rfc3339)
            .expect("valid RFC3339 test clock")
            .with_timezone(&Utc);
        Self {
            instant: Arc::new(Mutex::new(parsed)),
        }
    }

    pub fn set(&self, rfc3339: &str) {
        let parsed = DateTime::parse_from_rfc3339(rfc3339)
            .expect("valid RFC3339 test clock")
            .with_timezone(&Utc);
        *self.instant.lock().unwrap() = parsed;
    }
}

impl Clock for MutableClock {
    fn now_utc(&self) -> DateTime<Utc> {
        *self.instant.lock().unwrap()
    }
}

pub struct TestEnv {
    pub _temp: TempDir,
    pub vault: PathBuf,
    pub clock: MutableClock,
    pub note: NoteService,
}

pub fn test_env(timezone: &str) -> TestEnv {
    test_env_at(timezone, "2026-12-17T10:00:00Z")
}

pub fn test_env_at(timezone: &str, now: &str) -> TestEnv {
    let temp = tempfile::tempdir().expect("temp dir");
    let vault = temp.path().join("vault");
    let cache_base = temp.path().join("cache");
    NoteService::init(&vault, Some(timezone.to_string()), Some(cache_base.clone()))
        .expect("init vault");
    let clock = MutableClock::new(now);
    let note = NoteService::open(
        &vault,
        Some(cache_base.clone()),
        Arc::new(clock.clone()) as Arc<dyn Clock>,
    )
    .expect("open vault");
    TestEnv {
        _temp: temp,
        vault,
        clock,
        note,
    }
}

pub fn basic_create_input(title: &str, body: &str) -> CreateInput {
    CreateInput {
        title: title.to_string(),
        body: body.to_string(),
        ..CreateInput::default()
    }
}
