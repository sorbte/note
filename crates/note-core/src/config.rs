use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result, io_context};
use crate::platform;

pub const CONFIG_SCHEMA: u32 = 1;
pub const CONFIG_REL_PATH: &str = ".note/config.toml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ReviewPolicy {
    Fast,
    #[default]
    Normal,
    Slow,
    None,
}

impl ReviewPolicy {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "fast" => Some(Self::Fast),
            "normal" => Some(Self::Normal),
            "slow" => Some(Self::Slow),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[derive(Default)]
pub enum McpWriteMode {
    ReadOnly,
    CreateOnly,
    #[default]
    ReadWrite,
}

impl McpWriteMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "read-only" | "readonly" => Some(Self::ReadOnly),
            "create-only" | "createonly" => Some(Self::CreateOnly),
            "read-write" | "readwrite" => Some(Self::ReadWrite),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ReviewPolicyDays {
    pub fast: i64,
    pub normal: i64,
    pub slow: i64,
}

impl Default for ReviewPolicyDays {
    fn default() -> Self {
        Self {
            fast: 90,
            normal: 180,
            slow: 365,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct StdioConfig {
    /// Disabled by default; must be explicitly enabled by a human.
    pub enabled: bool,
    pub mode: McpWriteMode,
}

impl Default for StdioConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: McpWriteMode::ReadWrite,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct McpConfig {
    pub stdio: StdioConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct VaultConfig {
    pub schema: u32,
    pub timezone: String,
    pub default_review_policy: ReviewPolicy,
    pub ignored_paths: Vec<String>,
    pub lock_timeout_ms: u64,
    pub lease_default_ttl_seconds: u64,
    pub review_days: ReviewPolicyDays,
    pub mcp: McpConfig,
}

impl Default for VaultConfig {
    fn default() -> Self {
        Self {
            schema: CONFIG_SCHEMA,
            timezone: "UTC".into(),
            default_review_policy: ReviewPolicy::Normal,
            ignored_paths: Vec::new(),
            lock_timeout_ms: 5_000,
            lease_default_ttl_seconds: 600,
            review_days: ReviewPolicyDays::default(),
            mcp: McpConfig::default(),
        }
    }
}

impl VaultConfig {
    pub fn review_days_for(&self, policy: ReviewPolicy) -> Option<i64> {
        match policy {
            ReviewPolicy::Fast => Some(self.review_days.fast.max(0)),
            ReviewPolicy::Normal => Some(self.review_days.normal.max(0)),
            ReviewPolicy::Slow => Some(self.review_days.slow.max(0)),
            ReviewPolicy::None => None,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema != CONFIG_SCHEMA {
            return Err(CoreError::invalid_input(format!(
                "unsupported vault config schema {}; expected {CONFIG_SCHEMA}",
                self.schema
            )));
        }
        jiff::tz::TimeZone::get(&self.timezone).map_err(|_| {
            CoreError::invalid_input(format!("unknown IANA timezone: {}", self.timezone))
        })?;
        if self.lock_timeout_ms == 0 || self.lock_timeout_ms > 600_000 {
            return Err(CoreError::invalid_input(
                "lock_timeout_ms must be between 1 and 600000",
            ));
        }
        if self.lease_default_ttl_seconds == 0 {
            return Err(CoreError::invalid_input(
                "lease_default_ttl_seconds must be greater than zero",
            ));
        }
        Ok(())
    }
}

pub fn config_path(vault_root: &Path) -> PathBuf {
    vault_root.join(CONFIG_REL_PATH)
}

pub fn load_config(vault_root: &Path) -> Result<VaultConfig> {
    let path = config_path(vault_root);
    let bytes = fs::read(&path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            CoreError::not_found(
                "vault is not initialized (missing .note/config.toml); run `note init` first",
            )
        } else {
            io_context("failed to read vault config", err)
        }
    })?;
    let text = String::from_utf8(bytes)
        .map_err(|_| CoreError::invalid_input("vault config is not valid UTF-8"))?;
    let config: VaultConfig = toml::from_str(&text)
        .map_err(|err| CoreError::invalid_input(format!("invalid vault config: {err}")))?;
    config.validate()?;
    Ok(config)
}

pub fn save_config(vault_root: &Path, config: &VaultConfig) -> Result<()> {
    config.validate()?;
    let text = toml::to_string_pretty(config)
        .map_err(|err| CoreError::internal(format!("failed to encode vault config: {err}")))?;
    let path = config_path(vault_root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| io_context("failed to create config dir", err))?;
    }
    platform::atomic_replace(&path, text.as_bytes())
        .map_err(|err| io_context("failed to write vault config", err))?;
    Ok(())
}

/// Default per-user cache root. The actual index lives under
/// `<root>/<vault-key>/<format-version>/`.
pub fn default_cache_root() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("note").join("cache");
    }
    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME") {
        return PathBuf::from(xdg).join("note");
    }
    if cfg!(target_os = "macos")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home)
            .join("Library")
            .join("Caches")
            .join("note");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".cache").join("note");
    }
    std::env::temp_dir().join("note-cache")
}
