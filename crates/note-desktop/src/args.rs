//! Command line parsing for the desktop binary.
//!
//! Supported: `--vault <DIR>` (default `NOTE_VAULT` or current directory),
//! `--cache-dir <DIR>`, `--config-dir <DIR>`, `--hidden`, `--help`/`-h`.
//! Both `--flag value` and `--flag=value` forms are accepted.

use std::path::{Path, PathBuf};

pub const USAGE: &str = "\
note-desktop — 纯 Rust 原生桌面应用（笔记编辑 / 反向链接 / 图谱 / 后台巡检 / 本地 HTTP MCP）

用法:
  note-desktop [--vault <DIR>] [--cache-dir <DIR>] [--config-dir <DIR>] [--hidden]

选项:
  --vault <DIR>        vault 目录（缺省取 NOTE_VAULT 环境变量，否则为当前目录）
  --cache-dir <DIR>    索引缓存根目录（缺省使用系统用户缓存目录）
  --config-dir <DIR>   本机桌面配置目录（设置 / HTTP 令牌 / 巡检状态；缺省使用平台配置目录）
  --hidden             隐藏启动（驻留托盘并运行已启用的后台能力）
  -h, --help           显示本帮助
";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliArgs {
    pub vault: PathBuf,
    pub cache_dir: Option<PathBuf>,
    pub config_dir: Option<PathBuf>,
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedCli {
    Run(CliArgs),
    Help,
}

fn take_value(
    args: &[String],
    index: &mut usize,
    flag: &str,
    inline: Option<&str>,
) -> Result<String, String> {
    if let Some(value) = inline {
        if value.is_empty() {
            return Err(format!("选项 {flag} 需要一个非空参数"));
        }
        return Ok(value.to_string());
    }
    let Some(next) = args.get(*index + 1) else {
        return Err(format!("选项 {flag} 需要一个参数"));
    };
    if next == "--" || next.starts_with("--") {
        return Err(format!("选项 {flag} 需要一个参数（得到的是选项 `{next}`）"));
    }
    *index += 1;
    if next.is_empty() {
        return Err(format!("选项 {flag} 需要一个非空参数"));
    }
    Ok(next.clone())
}

/// Parse arguments with explicit environment/current-dir inputs (testable).
pub fn parse_args_with<I, S>(
    args: I,
    env_vault: Option<&str>,
    current_dir: &Path,
) -> Result<ParsedCli, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let args: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    let mut vault: Option<PathBuf> = None;
    let mut cache_dir: Option<PathBuf> = None;
    let mut config_dir: Option<PathBuf> = None;
    let mut hidden = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "-h" || arg == "--help" {
            return Ok(ParsedCli::Help);
        }
        if arg == "--hidden" {
            hidden = true;
            i += 1;
            continue;
        }
        if let Some(rest) = arg.strip_prefix("--hidden=") {
            return Err(format!("选项 --hidden 不接受参数（得到 `{rest}`）"));
        }
        if arg == "--" {
            if i + 1 < args.len() {
                return Err(format!("不支持的位置参数：`{}`", args[i + 1]));
            }
            break;
        }
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) => (flag, Some(value)),
            None => (arg, None),
        };
        match flag {
            "--vault" => {
                vault = Some(PathBuf::from(take_value(&args, &mut i, "--vault", inline)?));
            }
            "--cache-dir" => {
                cache_dir = Some(PathBuf::from(take_value(
                    &args,
                    &mut i,
                    "--cache-dir",
                    inline,
                )?));
            }
            "--config-dir" => {
                config_dir = Some(PathBuf::from(take_value(
                    &args,
                    &mut i,
                    "--config-dir",
                    inline,
                )?));
            }
            other if other.starts_with('-') => {
                return Err(format!("未知选项：`{other}`\n\n{USAGE}"));
            }
            other => {
                return Err(format!("不支持的位置参数：`{other}`\n\n{USAGE}"));
            }
        }
        i += 1;
    }
    let vault = vault.unwrap_or_else(|| {
        env_vault
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| current_dir.to_path_buf())
    });
    Ok(ParsedCli::Run(CliArgs {
        vault,
        cache_dir,
        config_dir,
        hidden,
    }))
}

/// Parse the process arguments (`std::env::args().skip(1)`).
pub fn parse_args<I, S>(args: I) -> Result<ParsedCli, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let env_vault = std::env::var("NOTE_VAULT").ok();
    let cwd = std::env::current_dir().map_err(|err| format!("无法读取当前目录：{err}"))?;
    parse_args_with(args, env_vault.as_deref(), &cwd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_env_vault_then_current_dir() {
        let cwd = Path::new("/work/here");
        let parsed = parse_args_with(Vec::<String>::new(), Some("/notes/vault"), cwd).unwrap();
        assert_eq!(
            parsed,
            ParsedCli::Run(CliArgs {
                vault: PathBuf::from("/notes/vault"),
                cache_dir: None,
                config_dir: None,
                hidden: false,
            })
        );
        let parsed = parse_args_with(Vec::<String>::new(), None, cwd).unwrap();
        let ParsedCli::Run(args) = parsed else {
            panic!("expected run")
        };
        assert_eq!(args.vault, cwd);
        let parsed = parse_args_with(Vec::<String>::new(), Some("   "), cwd).unwrap();
        let ParsedCli::Run(args) = parsed else {
            panic!("expected run")
        };
        assert_eq!(args.vault, cwd);
    }

    #[test]
    fn parses_all_flags_in_both_forms() {
        let cwd = Path::new("/work");
        let parsed = parse_args_with(
            [
                "--vault",
                "/vault/a",
                "--cache-dir=/tmp/cache",
                "--config-dir",
                "/tmp/config",
                "--hidden",
            ],
            Some("/ignored"),
            cwd,
        )
        .unwrap();
        assert_eq!(
            parsed,
            ParsedCli::Run(CliArgs {
                vault: PathBuf::from("/vault/a"),
                cache_dir: Some(PathBuf::from("/tmp/cache")),
                config_dir: Some(PathBuf::from("/tmp/config")),
                hidden: true,
            })
        );
        let parsed = parse_args_with(["--vault=/vault/b", "--hidden"], None, cwd).unwrap();
        let ParsedCli::Run(args) = parsed else {
            panic!("expected run")
        };
        assert_eq!(args.vault, PathBuf::from("/vault/b"));
        assert!(args.hidden);
        assert!(args.cache_dir.is_none());
    }

    #[test]
    fn help_and_errors() {
        assert_eq!(
            parse_args_with(["--help"], None, Path::new("/")).unwrap(),
            ParsedCli::Help
        );
        assert_eq!(
            parse_args_with(["-h"], None, Path::new("/")).unwrap(),
            ParsedCli::Help
        );
        for bad in [
            vec!["--vault"],
            vec!["--vault", "--hidden"],
            vec!["--vault="],
            vec!["--cache-dir"],
            vec!["--config-dir"],
            vec!["--bogus"],
            vec!["positional"],
            vec!["--hidden=yes"],
        ] {
            assert!(
                parse_args_with(bad.clone(), None, Path::new("/")).is_err(),
                "should fail: {bad:?}"
            );
        }
        let err = parse_args_with(["--vault", "--hidden"], None, Path::new("/")).unwrap_err();
        assert!(err.contains("--vault"), "{err}");
        let err = parse_args_with(["--nope"], None, Path::new("/")).unwrap_err();
        assert!(err.contains("--nope"), "{err}");
    }
}
