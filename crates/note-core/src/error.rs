use serde::{Deserialize, Serialize};
use thiserror::Error;

pub type Result<T> = std::result::Result<T, CoreError>;

/// Stable error codes exposed by the core, CLI and MCP adapters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    NotFound,
    AmbiguousId,
    RevisionConflict,
    InvalidInput,
    PathOutsideVault,
    TargetExists,
    Busy,
    LeaseHeld,
    LeaseLost,
    IndexUnavailable,
    ReadOnly,
    Internal,
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::NotFound => "NOT_FOUND",
            Self::AmbiguousId => "AMBIGUOUS_ID",
            Self::RevisionConflict => "REVISION_CONFLICT",
            Self::InvalidInput => "INVALID_INPUT",
            Self::PathOutsideVault => "PATH_OUTSIDE_VAULT",
            Self::TargetExists => "TARGET_EXISTS",
            Self::Busy => "BUSY",
            Self::LeaseHeld => "LEASE_HELD",
            Self::LeaseLost => "LEASE_LOST",
            Self::IndexUnavailable => "INDEX_UNAVAILABLE",
            Self::ReadOnly => "READ_ONLY",
            Self::Internal => "INTERNAL",
        };
        f.write_str(text)
    }
}

/// Actionable error returned by application services.
///
/// Messages never contain internal backtraces. `current_revision` is attached
/// to revision conflicts so callers can re-read and merge deliberately.
#[derive(Debug, Clone, Error, PartialEq, Eq, Serialize, Deserialize)]
#[error("{code}: {message}")]
pub struct CoreError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
}

impl CoreError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            current_revision: None,
            expires_at: None,
            details: None,
        }
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidInput, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn ambiguous_id(id: &str, count: usize) -> Self {
        Self::new(
            ErrorCode::AmbiguousId,
            format!("id {id} is used by {count} notes; refusing to guess"),
        )
    }

    pub fn revision_conflict(current_revision: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::RevisionConflict,
            message: "revision conflict; re-read the note, merge your intent onto the latest version, and retry with its revision".into(),
            current_revision: Some(current_revision.into()),
            expires_at: None,
            details: None,
        }
    }

    pub fn path_outside_vault(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::PathOutsideVault, message)
    }

    pub fn target_exists(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::TargetExists, message)
    }

    pub fn busy(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Busy, message)
    }

    pub fn lease_held(expires_at: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::LeaseHeld,
            message: "another writer holds an unexpired lease for this note; wait for it to expire or take over as a human".into(),
            current_revision: None,
            expires_at: Some(expires_at.into()),
            details: None,
        }
    }

    pub fn lease_lost(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::LeaseLost, message)
    }

    pub fn index_unavailable(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::IndexUnavailable, message)
    }

    pub fn read_only(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ReadOnly, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }

    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = Some(details);
        self
    }
}

impl From<std::io::Error> for CoreError {
    fn from(err: std::io::Error) -> Self {
        // Callers that need a stable domain code should map the error before
        // returning it to a client; raw OS messages are kept out of responses.
        let message = match err.kind() {
            std::io::ErrorKind::NotFound => "requested file does not exist",
            std::io::ErrorKind::PermissionDenied => "permission denied",
            std::io::ErrorKind::AlreadyExists => "target already exists",
            _ => "filesystem operation failed",
        };
        Self::internal(message)
    }
}

pub fn io_context(context: &str, err: std::io::Error) -> CoreError {
    CoreError::internal(format!("{context}: {}", err.kind()))
}
