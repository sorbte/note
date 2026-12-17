//! `note-desktop` binary entry point.
//!
//! Parses `--vault <DIR>` (default `NOTE_VAULT` or current directory),
//! `--cache-dir <DIR>`, `--config-dir <DIR>` and `--hidden`, opens the vault via
//! `note_core::NoteService::open_system`, starts the M4 background runtime
//! (`note_runtime::DesktopRuntime`) and launches the native eframe window.

use std::process::ExitCode;

use note_core::NoteService;
use note_desktop::app::{NoteApp, native_options};
use note_desktop::args::{ParsedCli, USAGE, parse_args};
use note_runtime::{DesktopRuntime, RuntimePaths};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("note-desktop: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_args(raw_args)? {
        ParsedCli::Help => {
            print!("{USAGE}");
            return Ok(());
        }
        ParsedCli::Run(cli) => cli,
    };
    let note = NoteService::open_system(&cli.vault, cli.cache_dir.clone()).map_err(|err| {
        format!(
            "无法打开 vault `{}`：{err}。若该目录尚未初始化为 note vault，请先运行 `note init --vault <DIR>`",
            cli.vault.display()
        )
    })?;
    let paths = match &cli.config_dir {
        Some(dir) => RuntimePaths::custom(dir.clone()),
        None => RuntimePaths::platform_default(),
    };
    let runtime = DesktopRuntime::new(note, paths)
        .map_err(|err| format!("初始化后台运行时失败（设置/HTTP/巡检/监听）：{err}"))?;
    let hidden = cli.hidden;
    let options = native_options(hidden);
    eframe::run_native(
        "note",
        options,
        Box::new(move |cc| Ok(Box::new(NoteApp::new(cc, runtime, hidden)) as Box<dyn eframe::App>)),
    )
    .map_err(|err| format!("启动桌面窗口失败：{err}"))
}
