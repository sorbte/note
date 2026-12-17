use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;

use chrono::NaiveDate;
use clap::{ArgAction, Parser, Subcommand, ValueEnum};
use note_core::config::{McpWriteMode, ReviewPolicy};
use note_core::doctor::run_doctor;
use note_core::model::{
    Actor, CreateInput, MoveInput, NoteKind, NoteStatus, Patch, TrustInput, UpdateInput,
    VerifyInput, WriteContext,
};
use note_core::search::SearchInput;
use note_core::{CoreError, ErrorCode, NoteService};
use serde::Serialize;

#[derive(Parser)]
#[command(
    name = "note",
    version,
    about = "note personal knowledge base (CLI + stdio MCP)"
)]
struct Cli {
    /// Vault directory (defaults to current directory). Can also use NOTE_VAULT.
    #[arg(long, global = true, env = "NOTE_VAULT")]
    vault: Option<PathBuf>,
    /// Cache base directory (defaults to the per-user cache dir). Can also use NOTE_CACHE_DIR.
    #[arg(long = "cache-dir", global = true, env = "NOTE_CACHE_DIR")]
    cache_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Initialize a vault (creates .note/config.toml, notes/ and assets/).
    Init {
        /// IANA timezone used to compute "today"; defaults to the system timezone.
        #[arg(long)]
        timezone: Option<String>,
    },
    /// Search the knowledge base (reconciles the cache first).
    Search {
        query: String,
        #[arg(long, value_delimiter = ',')]
        tags: Vec<String>,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        include_expired: bool,
        #[arg(long)]
        include_inactive: bool,
        #[arg(long)]
        include_untrusted: bool,
        #[arg(long, default_value_t = 8)]
        limit: usize,
    },
    /// Read a note by stable id or vault-relative .md path.
    Read {
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        path: Option<String>,
    },
    /// Create a new note.
    Create {
        title: String,
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<PathBuf>,
        #[arg(long)]
        summary: Option<String>,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long, value_delimiter = ',')]
        tags: Vec<String>,
        #[arg(long, value_delimiter = ',')]
        aliases: Vec<String>,
        #[arg(long = "applies-to", value_delimiter = ',')]
        applies_to: Vec<String>,
        #[arg(long = "source", value_delimiter = ',')]
        sources: Vec<String>,
        #[arg(long)]
        verified: bool,
        #[arg(long)]
        verification_basis: Option<String>,
        #[arg(long)]
        review_policy: Option<String>,
        #[arg(long)]
        review_after: Option<String>,
        #[arg(long)]
        expires_at: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long)]
        path: Option<String>,
    },
    /// Update specific fields of a note using expected_revision.
    Update {
        id: String,
        #[arg(long)]
        expected_revision: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<PathBuf>,
        #[arg(long)]
        append: Option<String>,
        #[arg(long)]
        append_file: Option<PathBuf>,
        #[arg(long)]
        summary: Option<String>,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long, value_delimiter = ',')]
        tags: Option<Vec<String>>,
        #[arg(long, value_delimiter = ',')]
        aliases: Option<Vec<String>>,
        #[arg(long = "applies-to", value_delimiter = ',')]
        applies_to: Option<Vec<String>>,
        #[arg(long = "source", value_delimiter = ',')]
        sources: Option<Vec<String>>,
        #[arg(long)]
        review_after: Option<String>,
        #[arg(long)]
        expires_at: Option<String>,
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        superseded_by: Option<String>,
    },
    /// Mark a note verified (records verified_by=human for CLI).
    Verify {
        id: String,
        #[arg(long)]
        expected_revision: String,
        #[arg(long)]
        verification_basis: Option<String>,
        #[arg(long)]
        review_policy: Option<String>,
        #[arg(long)]
        review_after: Option<String>,
        #[arg(long)]
        expires_at: Option<String>,
    },
    /// Record a trust review (records trust_reviewed_by=human for CLI).
    Trust {
        id: String,
        #[arg(long)]
        expected_revision: String,
        #[arg(long, action = ArgAction::Set)]
        trusted: bool,
        #[arg(long)]
        basis: Option<String>,
    },
    /// Rename or move a note file, preserving id and revision.
    Move {
        id: String,
        #[arg(long)]
        expected_revision: String,
        #[arg(long)]
        new_path: String,
        #[arg(long, default_value_t = true, action = ArgAction::Set)]
        update_backlinks: bool,
    },
    /// Permanently delete a note (no trash or undo).
    Delete {
        id: String,
        #[arg(long)]
        expected_revision: String,
        #[arg(long)]
        idempotency_key: String,
    },
    /// Human-only: adopt an unmanaged Markdown file in place, preserving its original text as the body.
    Adopt {
        /// Vault-relative path to an existing .md file not yet managed by note.
        path: String,
        /// Optional title; defaults to the first H1 or file stem.
        #[arg(long)]
        title: Option<String>,
    },
    /// Task-level lease operations.
    Lease {
        #[arg(value_enum)]
        action: LeaseAction,
        id: String,
        #[arg(long = "token", alias = "lease-token")]
        lease_token: Option<String>,
        #[arg(long)]
        ttl_seconds: Option<u64>,
    },
    /// Read or change vault configuration.
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
    /// Inspect note, link, trust, lease and cache health (read-only on Markdown).
    Doctor {
        /// Strictly hash every Markdown file instead of trusting stat fast-path.
        #[arg(long)]
        check: bool,
    },
    /// Force a full rebuild of the derived search cache.
    Reindex,
    /// Index cache operations.
    Index {
        #[command(subcommand)]
        command: IndexCommand,
    },
    /// Print the derived link graph.
    Graph,
    /// Show inbound links for a note (optionally for one block).
    Backlinks {
        id: String,
        #[arg(long)]
        block: Option<String>,
    },
    /// Run the stdio MCP server. Disabled by default; enable explicitly first.
    Mcp,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum LeaseAction {
    Acquire,
    Renew,
    Release,
    Takeover,
    Status,
}

#[derive(Subcommand)]
enum ConfigCommand {
    /// Print the resolved vault configuration.
    Get,
    /// Explicitly enable/disable stdio MCP and set its write mode.
    SetStdio {
        #[arg(long, action = ArgAction::Set)]
        enabled: bool,
        /// Omit to keep the currently configured mode (default read-write).
        #[arg(long)]
        mode: Option<String>,
    },
}

#[derive(Subcommand)]
enum IndexCommand {
    /// Show current cache generation and document counts.
    Status,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let _ = writeln!(std::io::stderr(), "error: {err}");
            ExitCode::from(exit_code(err.code))
        }
    }
}

fn exit_code(code: ErrorCode) -> u8 {
    match code {
        ErrorCode::InvalidInput | ErrorCode::PathOutsideVault => 2,
        ErrorCode::NotFound => 3,
        ErrorCode::RevisionConflict => 4,
        ErrorCode::Busy => 5,
        ErrorCode::LeaseHeld | ErrorCode::LeaseLost => 6,
        ErrorCode::TargetExists | ErrorCode::AmbiguousId => 7,
        ErrorCode::IndexUnavailable => 8,
        ErrorCode::ReadOnly => 9,
        ErrorCode::Internal => 1,
    }
}

fn vault_path(cli: &Cli) -> PathBuf {
    cli.vault
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

fn print_json<T: Serialize>(value: &T) -> Result<(), CoreError> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|_| CoreError::internal("failed to encode result as JSON"))?;
    let mut stdout = std::io::stdout().lock();
    writeln!(stdout, "{text}").map_err(|_| CoreError::internal("failed to write result"))?;
    Ok(())
}

fn read_body_arg(
    direct: Option<String>,
    file: Option<PathBuf>,
    allow_missing: bool,
) -> Result<Option<String>, CoreError> {
    if direct.is_some() && file.is_some() {
        return Err(CoreError::invalid_input(
            "provide only one of --body/--append or --body-file/--append-file",
        ));
    }
    if let Some(text) = direct {
        return Ok(Some(text));
    }
    if let Some(path) = file {
        let text = std::fs::read_to_string(&path)
            .map_err(|_| CoreError::invalid_input("failed to read body file as UTF-8"))?;
        return Ok(Some(text));
    }
    if allow_missing {
        Ok(None)
    } else {
        Err(CoreError::invalid_input("a body is required"))
    }
}

fn parse_policy(value: Option<String>) -> Result<Option<ReviewPolicy>, CoreError> {
    match value {
        None => Ok(None),
        Some(text) => ReviewPolicy::parse(text.trim()).map(Some).ok_or_else(|| {
            CoreError::invalid_input(format!(
                "invalid review_policy `{text}`; expected fast, normal, slow or none"
            ))
        }),
    }
}

fn parse_date(text: &str) -> Result<NaiveDate, CoreError> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").map_err(|_| {
        CoreError::invalid_input(format!("invalid date `{text}`; expected YYYY-MM-DD"))
    })
}

fn parse_optional_date(value: Option<String>) -> Result<Option<NaiveDate>, CoreError> {
    match value {
        None => Ok(None),
        Some(text) => parse_date(&text).map(Some),
    }
}

fn parse_date_patch(value: Option<String>) -> Result<Patch<NaiveDate>, CoreError> {
    match value {
        None => Ok(Patch::Missing),
        Some(text) if text.eq_ignore_ascii_case("null") => Ok(Patch::Null),
        Some(text) => parse_date(&text).map(Patch::Value),
    }
}

fn parse_string_patch(value: Option<String>) -> Patch<String> {
    match value {
        None => Patch::Missing,
        Some(text) if text.eq_ignore_ascii_case("null") => Patch::Null,
        Some(text) => Patch::Value(text),
    }
}

fn run(cli: Cli) -> Result<(), CoreError> {
    let vault = vault_path(&cli);
    let cache_override = cli.cache_dir.clone();
    match cli.command {
        Command::Init { timezone } => {
            let result = NoteService::init(&vault, timezone, cache_override)?;
            print_json(&result)
        }
        Command::Search {
            query,
            tags,
            kind,
            include_expired,
            include_inactive,
            include_untrusted,
            limit,
        } => {
            let note = NoteService::open_system(&vault, cache_override)?;
            let input = SearchInput {
                query,
                tags,
                kind: match kind {
                    Some(value) => {
                        Some(NoteKind::from_str(&value).map_err(CoreError::invalid_input)?)
                    }
                    None => None,
                },
                include_expired,
                include_inactive,
                include_untrusted,
                limit,
            };
            let output = note.search(&input)?;
            print_json(&output)
        }
        Command::Read { id, path } => {
            let note = NoteService::open_system(&vault, cache_override)?;
            let result = match (id, path) {
                (Some(id), None) => note.read_by_id(id.trim())?,
                (None, Some(path)) => note.read_by_path(path.trim())?,
                (Some(_), Some(_)) => {
                    return Err(CoreError::invalid_input(
                        "provide exactly one of --id or --path, not both",
                    ));
                }
                (None, None) => {
                    return Err(CoreError::invalid_input(
                        "provide exactly one of --id or --path",
                    ));
                }
            };
            print_json(&result)
        }
        Command::Create {
            title,
            body,
            body_file,
            summary,
            kind,
            tags,
            aliases,
            applies_to,
            sources,
            verified,
            verification_basis,
            review_policy,
            review_after,
            expires_at,
            idempotency_key,
            path,
        } => {
            let note = NoteService::open_system(&vault, cache_override)?;
            let body = read_body_arg(body, body_file, false)?.unwrap_or_default();
            let kind = match kind {
                Some(value) => Some(NoteKind::from_str(&value).map_err(CoreError::invalid_input)?),
                None => None,
            };
            let input = CreateInput {
                title,
                body,
                summary,
                kind,
                tags,
                aliases,
                applies_to,
                sources,
                verified,
                verification_basis,
                review_policy: parse_policy(review_policy)?,
                review_after: parse_optional_date(review_after)?,
                expires_at: parse_optional_date(expires_at)?,
                idempotency_key,
                path,
            };
            let result = note.create(input, Actor::Human)?;
            print_json(&result)
        }
        Command::Update {
            id,
            expected_revision,
            title,
            body,
            body_file,
            append,
            append_file,
            summary,
            kind,
            tags,
            aliases,
            applies_to,
            sources,
            review_after,
            expires_at,
            status,
            superseded_by,
        } => {
            let note = NoteService::open_system(&vault, cache_override)?;
            let body = read_body_arg(body, body_file, true)?;
            let append = read_body_arg(append, append_file, true)?;
            let kind = match kind {
                Some(value) => Some(NoteKind::from_str(&value).map_err(CoreError::invalid_input)?),
                None => None,
            };
            let status = match status {
                Some(value) => {
                    Some(NoteStatus::from_str(&value).map_err(CoreError::invalid_input)?)
                }
                None => None,
            };
            let input = UpdateInput {
                title,
                body,
                append,
                summary,
                kind,
                tags,
                aliases,
                applies_to,
                sources,
                review_after: parse_date_patch(review_after)?,
                expires_at: parse_date_patch(expires_at)?,
                status,
                superseded_by: parse_string_patch(superseded_by),
            };
            let context = WriteContext::human();
            let result = note.update(&id, &expected_revision, input, &context)?;
            print_json(&result)
        }
        Command::Verify {
            id,
            expected_revision,
            verification_basis,
            review_policy,
            review_after,
            expires_at,
        } => {
            let note = NoteService::open_system(&vault, cache_override)?;
            let input = VerifyInput {
                verification_basis,
                review_policy: parse_policy(review_policy)?,
                review_after: parse_date_patch(review_after)?,
                expires_at: parse_date_patch(expires_at)?,
            };
            let result = note.verify(&id, &expected_revision, input, &WriteContext::human())?;
            print_json(&result)
        }
        Command::Trust {
            id,
            expected_revision,
            trusted,
            basis,
        } => {
            let note = NoteService::open_system(&vault, cache_override)?;
            let input = TrustInput { trusted, basis };
            let result = note.trust(&id, &expected_revision, input, &WriteContext::human())?;
            print_json(&result)
        }
        Command::Move {
            id,
            expected_revision,
            new_path,
            update_backlinks,
        } => {
            let note = NoteService::open_system(&vault, cache_override)?;
            let input = MoveInput {
                id,
                expected_revision,
                new_path,
                update_backlinks,
            };
            let result = note.move_note(input, &WriteContext::human())?;
            print_json(&result)
        }
        Command::Delete {
            id,
            expected_revision,
            idempotency_key,
        } => {
            let note = NoteService::open_system(&vault, cache_override)?;
            let result = note.delete(
                &id,
                &expected_revision,
                &idempotency_key,
                &WriteContext::human(),
            )?;
            print_json(&result)
        }
        Command::Adopt { path, title } => {
            let note = NoteService::open_system(&vault, cache_override)?;
            let result = note.adopt(&path, title.as_deref())?;
            print_json(&result)
        }
        Command::Lease {
            action,
            id,
            lease_token,
            ttl_seconds,
        } => {
            let note = NoteService::open_system(&vault, cache_override)?;
            match action {
                LeaseAction::Acquire => print_json(&note.lease_acquire(&id, ttl_seconds)?),
                LeaseAction::Renew => {
                    let token = lease_token
                        .as_deref()
                        .ok_or_else(|| CoreError::invalid_input("lease renew requires --token"))?;
                    print_json(&note.lease_renew(&id, token, ttl_seconds)?)
                }
                LeaseAction::Release => {
                    let token = lease_token.as_deref().ok_or_else(|| {
                        CoreError::invalid_input("lease release requires --token")
                    })?;
                    print_json(&note.lease_release(&id, token)?)
                }
                LeaseAction::Takeover => print_json(&note.lease_takeover(&id)?),
                LeaseAction::Status => print_json(&note.lease_status(&id)?),
            }
        }
        Command::Config { command } => match command {
            ConfigCommand::Get => {
                let note = NoteService::open_system(&vault, cache_override)?;
                print_json(&note.config)
            }
            ConfigCommand::SetStdio { enabled, mode } => {
                let mut note = NoteService::open_system(&vault, cache_override)?;
                let mode = match mode {
                    Some(mode) => Some(McpWriteMode::parse(mode.trim()).ok_or_else(|| {
                        CoreError::invalid_input(format!(
                            "invalid stdio mode `{mode}`; expected read-only, create-only or read-write"
                        ))
                    })?),
                    None => None,
                };
                let config = note.set_stdio_config(enabled, mode)?;
                print_json(&config)
            }
        },
        Command::Doctor { check } => {
            let note = NoteService::open_system(&vault, cache_override)?;
            let report = run_doctor(&note, check)?;
            print_json(&report)
        }
        Command::Reindex => {
            let note = NoteService::open_system(&vault, cache_override)?;
            print_json(&note.reindex()?)
        }
        Command::Index {
            command: IndexCommand::Status,
        } => {
            let note = NoteService::open_system(&vault, cache_override)?;
            print_json(&note.index_status()?)
        }
        Command::Graph => {
            let note = NoteService::open_system(&vault, cache_override)?;
            print_json(&note.graph()?)
        }
        Command::Backlinks { id, block } => {
            let note = NoteService::open_system(&vault, cache_override)?;
            print_json(&note.backlinks(&id, block.as_deref())?)
        }
        Command::Mcp => {
            let note = NoteService::open_system(&vault, cache_override)?;
            if !note.config.mcp.stdio.enabled {
                return Err(CoreError::invalid_input(
                    "stdio MCP is disabled for this vault; enable it explicitly with `note config set-stdio --enabled true`",
                ));
            }
            let mode = note.config.mcp.stdio.mode;
            let stdin = std::io::stdin();
            let stdout = std::io::stdout();
            note_mcp::serve_stdio(&note, mode, stdin.lock(), stdout.lock())
                .map_err(|_| CoreError::internal("stdio MCP transport failed"))?;
            Ok(())
        }
    }
}
