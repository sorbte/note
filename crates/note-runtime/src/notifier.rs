//! System notification abstraction. The platform implementation is
//! best-effort: failures are returned to the caller and never panic or block a
//! patrol run. Notification contents stay out of logs.
//!
//! Windows: toasts are sent through WinRT using notify-rust's default AUMID
//! (`Toast::POWERSHELL_APP_ID`, i.e. the registered Windows PowerShell toast
//! identity). note ships no packaged app identity/AUMID, and WinRT silently
//! drops toasts for unregistered AUMIDs while reporting success, so no custom
//! `app_id` is set. The toast may therefore be attributed to Windows
//! PowerShell (or "Windows PowerShell" in Action Center); we do not claim a
//! registered "note" app identity.

/// Sink for OS-level notifications.
pub trait SystemNotifier: Send + Sync {
    fn notify(&self, title: &str, body: &str) -> std::result::Result<(), String>;
}

/// Real desktop notifier backed by `notify-rust` (XDG on Linux, Notification
/// Center on macOS, WinRT toast on Windows). In headless environments `show()`
/// simply returns an error, which the patrol engine records on the run.
#[derive(Clone, Copy, Debug, Default)]
pub struct DesktopNotifier;

impl DesktopNotifier {
    pub fn new() -> Self {
        Self
    }
}

impl SystemNotifier for DesktopNotifier {
    fn notify(&self, title: &str, body: &str) -> std::result::Result<(), String> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        {
            platform_notify_guarded(title, body)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            let _ = (title, body);
            Err("当前平台不支持系统通知".to_string())
        }
    }
}

/// Build (but do not show) the platform notification payload. Kept separate so
/// tests can inspect the payload without popping a real toast.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn build_notification(title: &str, body: &str) -> notify_rust::Notification {
    let mut notification = notify_rust::Notification::new();
    notification.summary(title).body(body).appname("note");
    // Deliberately do NOT call `notification.app_id("note")` on Windows:
    // "note" is not a registered AppUserModelID, so WinRT would silently drop
    // the toast while `show()` still returned Ok. Leaving `app_id` unset makes
    // notify-rust use `Toast::POWERSHELL_APP_ID`, a registered identity that
    // actually displays the toast (attributed to Windows PowerShell, since
    // note has no packaged AUMID of its own).
    notification
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn platform_notify(title: &str, body: &str) -> std::result::Result<(), String> {
    let notification = build_notification(title, body);
    match notification.show() {
        Ok(_) => Ok(()),
        // Error text comes from the desktop notification backend; it never
        // contains the notification body (note titles).
        Err(err) => Err(format!("系统通知发送失败：{err}")),
    }
}

/// Best-effort guard so a panicking platform notification backend can never
/// unwind into the patrol engine. Errors (including a caught panic) are
/// reported on the patrol run without including notification contents.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn platform_notify_guarded(title: &str, body: &str) -> std::result::Result<(), String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        platform_notify(title, body)
    })) {
        Ok(result) => result,
        Err(_) => Err("系统通知发送失败：平台通知组件异常".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_notifier_is_constructible_and_object_safe() {
        let notifier: std::sync::Arc<dyn SystemNotifier> =
            std::sync::Arc::new(DesktopNotifier::new());
        // Do not actually call `notify` in tests/CI (would pop a real toast).
        assert!(std::sync::Arc::strong_count(&notifier) == 1);
    }

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    #[test]
    fn notification_payload_keeps_summary_body_and_appname() {
        // Build the payload only; never call show() in tests (no real toast).
        let notification = build_notification("note 巡检", "巡检完成：共发现 1 个问题。");
        assert_eq!(notification.summary, "note 巡检");
        assert_eq!(notification.body, "巡检完成：共发现 1 个问题。");
        assert_eq!(notification.appname, "note");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_notification_uses_default_registered_aumid_not_note() {
        // notify-rust keeps `app_id` private on Windows, but `Notification`
        // derives Debug, which lets us assert no custom AUMID was configured:
        // `app_id: None` makes notify-rust fall back to Toast::POWERSHELL_APP_ID.
        let notification = build_notification("note 巡检", "摘要");
        let rendered = format!("{notification:?}");
        assert!(
            rendered.contains("app_id: None"),
            "Windows toast must use notify-rust's default registered AUMID, got: {rendered}"
        );
        assert!(
            !rendered.contains("app_id: Some(\"note\")"),
            "unregistered custom AUMID \"note\" must not be set: {rendered}"
        );
    }
}
