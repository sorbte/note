//! Deterministic fault injection for crash-recovery tests.
//!
//! Hooks are compiled only into debug/test builds (`debug_assertions`) and do
//! nothing unless `NOTE_TEST_FAULT` is explicitly set. Release builds contain
//! no environment-controlled abort or I/O failure path.
//!
//! Syntax: `NOTE_TEST_FAULT="abort:atomic:partial_temp|notes/a.md;fail:atomic:replace|.note/leases"`
//! Each rule is `MODE:POINT|SUBJECT_SUBSTRING` (the `|SUBJECT_SUBSTRING` part
//! may be omitted/empty to match any subject). Forward or backslashes in the
//! subject are normalized for matching.

#[cfg(debug_assertions)]
fn rule_matches(mode: &str, point: &str, subject: &std::path::Path) -> bool {
    let Ok(spec) = std::env::var("NOTE_TEST_FAULT") else {
        return false;
    };
    let subject = subject.to_string_lossy().replace('\\', "/");
    spec.split(';')
        .map(str::trim)
        .filter(|rule| !rule.is_empty())
        .any(|rule| {
            let (pattern, wanted_subject) = rule.split_once('|').unwrap_or((rule, ""));
            let Some((wanted_mode, wanted_point)) = pattern.split_once(':') else {
                return false;
            };
            wanted_mode == mode
                && wanted_point == point
                && (wanted_subject.is_empty() || subject.contains(wanted_subject))
        })
}

#[inline]
pub fn abort_at(point: &str, subject: &std::path::Path) {
    #[cfg(debug_assertions)]
    if rule_matches("abort", point, subject) {
        // Emulate a sudden power loss: no unwinding, no destructors, no
        // cleanup, and no further writes after this boundary.
        std::process::abort();
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = (point, subject);
    }
}

#[inline]
pub fn fail_at(point: &str, subject: &std::path::Path) -> bool {
    #[cfg(debug_assertions)]
    {
        rule_matches("fail", point, subject)
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = (point, subject);
        false
    }
}
