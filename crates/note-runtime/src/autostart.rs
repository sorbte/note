//! Login autostart support.
//!
//! The real backend registers the current executable through `auto-launch` with
//! `--hidden --vault <abs> --cache-dir <abs cache root> --config-dir <abs>` so
//! the login-launched app reopens the same vault, cache and local settings (and
//! therefore the same HTTP/patrol configuration). It is only invoked when the
//! user explicitly toggles the setting (or when the persisted setting says
//! autostart is on at start-up, to repair a moved executable/args). Pure
//! content generators are exposed so tests can verify the launch command
//! without touching the real login items. No token or secret is ever part of
//! the registered command line.

use std::path::{Path, PathBuf};

use auto_launch::AutoLaunchBuilder;
use note_core::NoteService;

use crate::RuntimePaths;

/// Application name used for the login item.
pub const AUTOSTART_APP_NAME: &str = "note";
/// Argument passed on login so the GUI starts hidden in the tray/background.
pub const AUTOSTART_HIDDEN_ARG: &str = "--hidden";
/// Vault argument: the absolute vault root to reopen.
pub const AUTOSTART_VAULT_ARG: &str = "--vault";
/// Cache argument: the cache *root* passed to `note-desktop --cache-dir`.
pub const AUTOSTART_CACHE_DIR_ARG: &str = "--cache-dir";
/// Local desktop config directory argument (`--config-dir`).
pub const AUTOSTART_CONFIG_DIR_ARG: &str = "--config-dir";

/// Make a launch path absolute without touching the filesystem. Already
/// absolute paths are kept verbatim (including Windows `\\?\` canonical roots).
fn absolute_launch_path(path: &Path) -> Result<PathBuf, String> {
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }
    let cwd = std::env::current_dir()
        .map_err(|err| format!("无法解析当前工作目录以生成开机自启绝对路径：{err}"))?;
    Ok(cwd.join(path))
}

fn path_argument(path: &Path) -> Result<String, String> {
    path.to_str().map(ToOwned::to_owned).ok_or_else(|| {
        format!(
            "开机自启参数路径不是有效的 UTF-8，无法注册：{}",
            path.display()
        )
    })
}

/// `NoteService::cache_dir` is the final per-vault cache directory
/// (`<cache-root>/<vault-key>/<FORMAT_VERSION>`), while the desktop CLI's
/// `--cache-dir` option (passed to `NoteService::open_system` as its cache root
/// override) is the *root* from which `note-core` derives that directory.
/// Return the root so the login-launched app resolves to exactly the same
/// cache directory instead of a doubly-nested one. The derived root is
/// verified by round-tripping through `note_core::index::vault_cache_dir`.
pub fn autostart_cache_root(note: &NoteService) -> PathBuf {
    let final_dir = &note.cache_dir;
    if let Some(candidate) = final_dir.parent().and_then(Path::parent)
        && note_core::index::vault_cache_dir(candidate, &note.vault_root) == *final_dir
    {
        return candidate.to_path_buf();
    }
    // Unexpected layout (e.g. a custom embedding): fall back to the configured
    // cache directory itself so the argument is still present.
    final_dir.clone()
}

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
    /// Minimal `executable --hidden` spec. Kept for callers that only need the
    /// hidden-launch form; `DesktopRuntime` registers the full runtime spec via
    /// [`AutostartSpec::for_note_runtime`].
    pub fn new(executable: PathBuf) -> Self {
        Self {
            app_name: AUTOSTART_APP_NAME.to_string(),
            executable,
            args: vec![AUTOSTART_HIDDEN_ARG.to_string()],
        }
    }

    /// Full desktop launch spec with a stable argument order:
    /// `--hidden --vault <ABS_VAULT> --cache-dir <ABS_CACHE_ROOT> --config-dir <ABS_CONFIG_DIR>`.
    /// Every path argument is made absolute (relative paths are resolved
    /// against the current working directory); the executable is made absolute
    /// as well. `auto-launch` quotes arguments containing spaces or special
    /// characters for the platform when the login item is registered.
    pub fn for_note_runtime(
        executable: PathBuf,
        vault_root: &Path,
        cache_root: &Path,
        config_dir: &Path,
    ) -> Result<Self, String> {
        let executable = absolute_launch_path(&executable)?;
        let vault_root = absolute_launch_path(vault_root)?;
        let cache_root = absolute_launch_path(cache_root)?;
        let config_dir = absolute_launch_path(config_dir)?;
        let args = vec![
            AUTOSTART_HIDDEN_ARG.to_string(),
            AUTOSTART_VAULT_ARG.to_string(),
            path_argument(&vault_root)?,
            AUTOSTART_CACHE_DIR_ARG.to_string(),
            path_argument(&cache_root)?,
            AUTOSTART_CONFIG_DIR_ARG.to_string(),
            path_argument(&config_dir)?,
        ];
        Ok(Self {
            app_name: AUTOSTART_APP_NAME.to_string(),
            executable,
            args,
        })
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
        let mut command = windows_quote(&self.executable.to_string_lossy(), true);
        for arg in &self.args {
            command.push(' ');
            command.push_str(&windows_quote(arg, false));
        }
        command
    }

    pub fn launch_agent_label(&self) -> String {
        format!("io.note.{}", self.app_name)
    }
}

/// Quote one Windows command-line argument using the C runtime rules (the same
/// rules `auto-launch` uses for the real registry value). `force_quote` is used
/// for the executable path, which is always quoted.
fn windows_quote(value: &str, force_quote: bool) -> String {
    if !force_quote && !value.is_empty() && !value.chars().any(|c| c.is_whitespace() || c == '"') {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in value.chars() {
        if ch == '\\' {
            backslashes += 1;
            continue;
        }
        let count = if ch == '"' {
            backslashes * 2 + 1
        } else {
            backslashes
        };
        for _ in 0..count {
            out.push('\\');
        }
        out.push(ch);
        backslashes = 0;
    }
    // Double trailing backslashes so they cannot escape the closing quote.
    for _ in 0..backslashes * 2 {
        out.push('\\');
    }
    out.push('"');
    out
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

    /// Real backend for the running desktop app. Registers the current
    /// executable with `--hidden --vault <vault_root> --cache-dir <cache root>
    /// --config-dir <config_dir>` so a login launch reopens the same vault,
    /// cache and local settings (HTTP token/patrol state live in config_dir).
    pub fn for_note_runtime(
        note: &NoteService,
        paths: &RuntimePaths,
    ) -> std::result::Result<Self, String> {
        let executable = std::env::current_exe()
            .map_err(|err| format!("无法解析当前可执行文件路径，不能设置开机自启：{err}"))?;
        let cache_root = autostart_cache_root(note);
        Ok(Self {
            spec: AutostartSpec::for_note_runtime(
                executable,
                &note.vault_root,
                &cache_root,
                &paths.config_dir,
            )?,
        })
    }

    pub fn for_current_executable() -> std::result::Result<Self, String> {
        Ok(Self {
            spec: AutostartSpec::for_current_executable()?,
        })
    }

    /// The launch specification this backend registers (useful for diagnostics
    /// and tests; inspecting it never touches the registry/login items).
    pub fn spec(&self) -> &AutostartSpec {
        &self.spec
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

    #[test]
    fn runtime_spec_contains_absolute_vault_cache_config_args() {
        let base = std::env::temp_dir().join("note autostart runtime spec");
        let executable = base.join("note-desktop.exe");
        let vault = base.join("vault with space");
        let cache = base.join("cache root with space");
        let config = base.join("config dir with space");
        let spec = AutostartSpec::for_note_runtime(executable.clone(), &vault, &cache, &config)
            .expect("spec builds");
        assert_eq!(spec.app_name, "note");
        assert_eq!(spec.executable, executable);
        assert_eq!(
            spec.args,
            vec![
                "--hidden".to_string(),
                "--vault".to_string(),
                vault.to_string_lossy().into_owned(),
                "--cache-dir".to_string(),
                cache.to_string_lossy().into_owned(),
                "--config-dir".to_string(),
                config.to_string_lossy().into_owned(),
            ]
        );
        for index in [2, 4, 6] {
            assert!(
                Path::new(&spec.args[index]).is_absolute(),
                "arg not absolute: {}",
                spec.args[index]
            );
        }
        // Stable argument order (clear flags then values).
        let again = AutostartSpec::for_note_runtime(executable, &vault, &cache, &config).unwrap();
        assert_eq!(spec, again);
        // Secrets never enter the launch command.
        let command = spec.windows_run_command();
        let lower = command.to_ascii_lowercase();
        assert!(
            !lower.contains("token") && !lower.contains("bearer"),
            "{command}"
        );
    }

    #[test]
    fn runtime_spec_makes_relative_paths_absolute() {
        let cwd = std::env::current_dir().expect("cwd");
        let spec = AutostartSpec::for_note_runtime(
            PathBuf::from("note-desktop"),
            Path::new("my vault"),
            Path::new("cache root"),
            Path::new("config dir"),
        )
        .expect("spec builds");
        assert_eq!(spec.executable, cwd.join("note-desktop"));
        assert_eq!(PathBuf::from(&spec.args[2]), cwd.join("my vault"));
        assert_eq!(PathBuf::from(&spec.args[4]), cwd.join("cache root"));
        assert_eq!(PathBuf::from(&spec.args[6]), cwd.join("config dir"));
        for index in [2, 4, 6] {
            assert!(Path::new(&spec.args[index]).is_absolute());
        }
    }

    #[test]
    fn linux_desktop_entry_includes_runtime_arguments_with_quoting() {
        let base = std::env::temp_dir().join("note autostart linux");
        let executable = base.join("note desktop");
        let vault = base.join("vault a");
        let cache = base.join("cache a");
        let config = base.join("config a");
        let spec = AutostartSpec::for_note_runtime(executable.clone(), &vault, &cache, &config)
            .expect("spec builds");
        let entry = spec.linux_desktop_entry();
        let expected = format!(
            "Exec={} --hidden --vault {} --cache-dir {} --config-dir {}\n",
            desktop_exec_quote(&executable),
            desktop_exec_quote(&vault),
            desktop_exec_quote(&cache),
            desktop_exec_quote(&config),
        );
        assert!(entry.contains(&expected), "{entry}");
        assert!(entry.contains("X-GNOME-Autostart-enabled=true"));
    }

    #[test]
    fn macos_launch_agent_includes_runtime_arguments() {
        let base = std::env::temp_dir().join("note autostart macos");
        let executable = base.join("note desktop");
        let vault = base.join("vault a");
        let cache = base.join("cache a");
        let config = base.join("config a");
        let spec = AutostartSpec::for_note_runtime(executable.clone(), &vault, &cache, &config)
            .expect("spec builds");
        let plist = spec.macos_launch_agent_plist();
        let expected = format!(
            "<string>{}</string><string>--hidden</string><string>--vault</string><string>{}</string><string>--cache-dir</string><string>{}</string><string>--config-dir</string><string>{}</string>",
            xml_escape(&executable.to_string_lossy()),
            xml_escape(&vault.to_string_lossy()),
            xml_escape(&cache.to_string_lossy()),
            xml_escape(&config.to_string_lossy()),
        );
        assert!(plist.contains(&expected), "{plist}");
        assert!(plist.contains("<key>RunAtLoad</key><true/>"), "{plist}");
    }

    #[test]
    fn windows_run_command_quotes_runtime_arguments_with_spaces() {
        let spec = AutostartSpec {
            app_name: "note".to_string(),
            executable: PathBuf::from(r"C:\Program Files\note\note-desktop.exe"),
            args: vec![
                "--hidden".to_string(),
                "--vault".to_string(),
                r"C:\Users\Test User\My Vault".to_string(),
                "--cache-dir".to_string(),
                r"D:\Cache Root\".to_string(),
                "--config-dir".to_string(),
                r"E:\Config Dir".to_string(),
            ],
        };
        let command = spec.windows_run_command();
        assert_eq!(
            command,
            r#""C:\Program Files\note\note-desktop.exe" --hidden --vault "C:\Users\Test User\My Vault" --cache-dir "D:\Cache Root\\" --config-dir "E:\Config Dir""#
        );
    }

    #[test]
    fn system_autostart_launcher_uses_runtime_vault_cache_config_args() {
        // Build the AutoLaunch object only: never call enable/disable/is_enabled
        // here, because those mutate the real login configuration.
        let base = std::env::temp_dir().join("note autostart launcher");
        let spec = AutostartSpec::for_note_runtime(
            base.join("note-desktop"),
            &base.join("vault a"),
            &base.join("cache a"),
            &base.join("config a"),
        )
        .expect("spec builds");
        let backend = SystemAutostart { spec: spec.clone() };
        let launcher = backend.launcher().expect("launcher builds on desktop OS");
        assert_eq!(launcher.get_app_name(), "note");
        assert_eq!(PathBuf::from(launcher.get_app_path()), spec.executable);
        assert_eq!(launcher.get_args(), spec.args.as_slice());
        assert_eq!(backend.spec(), &spec);
    }
}
