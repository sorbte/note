//! Login autostart support.
//!
//! The real backend registers the current executable with the `--hidden` flag
//! through `auto-launch` and is only invoked when the user explicitly toggles
//! the setting (or when the persisted setting says autostart is on at start-up,
//! to repair a moved executable). Pure content generators are exposed so tests
//! can verify the launch command without touching the real login items.

use std::path::{Path, PathBuf};

use auto_launch::AutoLaunchBuilder;

/// Application name used for the login item.
pub const AUTOSTART_APP_NAME: &str = "note";
/// Argument passed on login so the GUI starts hidden in the tray/background.
pub const AUTOSTART_HIDDEN_ARG: &str = "--hidden";

/// Platform backend used by [`crate::DesktopRuntime`]. Tests inject a fake.
pub trait AutostartBackend: Send + Sync {
    fn set_enabled(&self, enabled: bool) -> std::result::Result<(), String>;
    fn is_enabled(&self) -> std::result::Result<bool, String>;
}

/// Pure description of the login launch command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutostartSpec {
    pub app_name: String,
    pub executable: PathBuf,
    pub args: Vec<String>,
}

impl AutostartSpec {
    pub fn new(executable: PathBuf) -> Self {
        Self {
            app_name: AUTOSTART_APP_NAME.to_string(),
            executable,
            args: vec![AUTOSTART_HIDDEN_ARG.to_string()],
        }
    }

    pub fn for_current_executable() -> std::result::Result<Self, String> {
        let executable = std::env::current_exe()
            .map_err(|err| format!("无法解析当前可执行文件路径，不能设置开机自启：{err}"))?;
        Ok(Self::new(executable))
    }

    /// Contents of an XDG autostart `.desktop` entry (Linux/BSD).
    pub fn linux_desktop_entry(&self) -> String {
        let mut exec = desktop_exec_quote(&self.executable);
        for arg in &self.args {
            exec.push(' ');
            exec.push_str(&desktop_exec_quote(Path::new(arg)));
        }
        format!(
            "[Desktop Entry]\nType=Application\nName={name}\nComment=note desktop background service\nExec={exec}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            name = self.app_name,
        )
    }

    /// Contents of a macOS LaunchAgent plist.
    pub fn macos_launch_agent_plist(&self) -> String {
        let mut args = String::new();
        args.push_str("<string>");
        args.push_str(&xml_escape(&self.executable.to_string_lossy()));
        args.push_str("</string>");
        for arg in &self.args {
            args.push_str("<string>");
            args.push_str(&xml_escape(arg));
            args.push_str("</string>");
        }
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key><string>{label}</string>\n  <key>ProgramArguments</key>\n  <array>{args}</array>\n  <key>RunAtLoad</key><true/>\n  <key>KeepAlive</key><false/>\n</dict>\n</plist>\n",
            label = xml_escape(&format!("io.note.{}", self.app_name)),
        )
    }

    /// Command line registered under `HKCU\\...\\Run` on Windows.
    pub fn windows_run_command(&self) -> String {
        let mut command = format!("\"{}\"", self.executable.to_string_lossy());
        for arg in &self.args {
            command.push(' ');
            if arg.chars().any(|c| c.is_whitespace() || c == '"') {
                command.push('"');
                command.push_str(&arg.replace('"', "\\\""));
                command.push('"');
            } else {
                command.push_str(arg);
            }
        }
        command
    }

    pub fn launch_agent_label(&self) -> String {
        format!("io.note.{}", self.app_name)
    }
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Quote one Exec argument according to the freedesktop Desktop Entry spec.
fn desktop_exec_quote(path: &Path) -> String {
    let text = path.to_string_lossy();
    let needs_quotes = text.is_empty()
        || text.chars().any(|c| {
            c.is_whitespace()
                || matches!(
                    c,
                    '"' | '\''
                        | '\\'
                        | '`'
                        | '$'
                        | ';'
                        | '&'
                        | '|'
                        | '<'
                        | '>'
                        | '('
                        | ')'
                        | '*'
                        | '?'
                        | '#'
                        | '~'
                        | '='
                        | '%'
                )
        });
    if !needs_quotes {
        return text.into_owned();
    }
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for ch in text.chars() {
        match ch {
            '"' | '`' | '$' | '\\' => {
                quoted.push('\\');
                quoted.push(ch);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(ch),
        }
    }
    quoted.push('"');
    quoted
}

/// Real platform autostart backend.
pub struct SystemAutostart {
    spec: AutostartSpec,
}

impl SystemAutostart {
    pub fn new(executable: PathBuf) -> Self {
        Self {
            spec: AutostartSpec::new(executable),
        }
    }

    pub fn for_current_executable() -> std::result::Result<Self, String> {
        Ok(Self {
            spec: AutostartSpec::for_current_executable()?,
        })
    }

    fn launcher(&self) -> std::result::Result<auto_launch::AutoLaunch, String> {
        let path =
            self.spec.executable.to_str().ok_or_else(|| {
                "当前可执行文件路径不是有效的 UTF-8，不能设置开机自启".to_string()
            })?;
        let mut builder = AutoLaunchBuilder::new();
        builder
            .set_app_name(&self.spec.app_name)
            .set_app_path(path)
            .set_args(&self.spec.args);
        #[cfg(target_os = "windows")]
        builder.set_windows_enable_mode(auto_launch::WindowsEnableMode::CurrentUser);
        builder
            .build()
            .map_err(|err| format!("构造开机自启项失败：{err}"))
    }
}

impl AutostartBackend for SystemAutostart {
    fn set_enabled(&self, enabled: bool) -> std::result::Result<(), String> {
        let launcher = self.launcher()?;
        if enabled {
            launcher
                .enable()
                .map_err(|err| format!("注册开机自启失败：{err}"))
        } else {
            launcher
                .disable()
                .map_err(|err| format!("取消开机自启失败：{err}"))
        }
    }

    fn is_enabled(&self) -> std::result::Result<bool, String> {
        self.launcher()?
            .is_enabled()
            .map_err(|err| format!("查询开机自启状态失败：{err}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_uses_current_executable_and_hidden_flag() {
        let spec = AutostartSpec::new(PathBuf::from("/opt/note bin/note-desktop"));
        assert_eq!(spec.app_name, "note");
        assert_eq!(spec.args, vec!["--hidden".to_string()]);
        assert_eq!(spec.executable, PathBuf::from("/opt/note bin/note-desktop"));
    }

    #[test]
    fn linux_desktop_entry_is_valid_and_quoted() {
        let spec = AutostartSpec::new(PathBuf::from("/opt/note bin/note-desktop"));
        let entry = spec.linux_desktop_entry();
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains("Type=Application\n"));
        assert!(
            entry.contains("Exec=\"/opt/note bin/note-desktop\" --hidden\n"),
            "{entry}"
        );
        assert!(entry.contains("X-GNOME-Autostart-enabled=true"));

        // Paths without spaces stay unquoted, but the hidden flag is present.
        let plain =
            AutostartSpec::new(PathBuf::from("/usr/bin/note-desktop")).linux_desktop_entry();
        assert!(
            plain.contains("Exec=/usr/bin/note-desktop --hidden\n"),
            "{plain}"
        );

        // Special characters are escaped for the Exec key.
        let tricky = AutostartSpec::new(PathBuf::from("/tmp/a\"b$c/note")).linux_desktop_entry();
        assert!(
            tricky.contains("Exec=\"/tmp/a\\\"b\\$c/note\" --hidden\n"),
            "{tricky}"
        );
    }

    #[test]
    fn macos_launch_agent_contains_executable_and_args() {
        let spec = AutostartSpec::new(PathBuf::from("/Applications/note & co/note-desktop"));
        let plist = spec.macos_launch_agent_plist();
        assert!(plist.contains("<key>ProgramArguments</key>"));
        assert!(
            plist.contains("<string>/Applications/note &amp; co/note-desktop</string>"),
            "{plist}"
        );
        assert!(plist.contains("<string>--hidden</string>"), "{plist}");
        assert!(plist.contains("<key>RunAtLoad</key><true/>"), "{plist}");
        assert!(plist.contains("<string>io.note.note</string>"), "{plist}");
        assert_eq!(spec.launch_agent_label(), "io.note.note");
    }

    #[test]
    fn windows_run_command_quotes_executable() {
        let spec = AutostartSpec::new(PathBuf::from(r"C:\Program Files\note\note-desktop.exe"));
        let command = spec.windows_run_command();
        assert_eq!(
            command,
            "\"C:\\Program Files\\note\\note-desktop.exe\" --hidden"
        );
        let plain = AutostartSpec::new(PathBuf::from(r"C:\note\desktop.exe")).windows_run_command();
        assert_eq!(plain, "\"C:\\note\\desktop.exe\" --hidden");
    }

    #[test]
    fn system_autostart_builds_launcher_without_touching_login_items() {
        // Only build the launcher object; never call enable/disable/is_enabled
        // here, since those mutate the real user login configuration.
        let spec = AutostartSpec::new(PathBuf::from("/tmp/note-desktop"));
        let mut builder = AutoLaunchBuilder::new();
        builder
            .set_app_name(&spec.app_name)
            .set_app_path(&spec.executable.to_string_lossy())
            .set_args(&spec.args);
        let launcher = builder.build().expect("launcher builds on desktop OS");
        assert_eq!(launcher.get_args(), &["--hidden".to_string()]);
        assert_eq!(launcher.get_app_name(), "note");
    }
}
