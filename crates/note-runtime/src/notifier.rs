//! System notification abstraction. The platform implementation is
//! best-effort: failures are returned to the caller and never panic or block a
//! patrol run. Notification contents stay out of logs.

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

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn platform_notify(title: &str, body: &str) -> std::result::Result<(), String> {
    let mut notification = notify_rust::Notification::new();
    notification.summary(title).body(body).appname("note");
    #[cfg(target_os = "windows")]
    notification.app_id("note");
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
}
