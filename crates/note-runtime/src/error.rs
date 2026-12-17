//! Runtime error type shared by all M4 background services.

use std::fmt;

/// Error returned by the runtime facade. Messages are safe to surface in the
/// GUI/logs: callers must never include bearer tokens or note bodies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeError {
    message: String,
}

impl RuntimeError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    /// Build a diagnostic for a failed filesystem operation.
    pub fn io(context: impl AsRef<str>, err: &std::io::Error) -> Self {
        Self::new(format!("{}: {}", context.as_ref(), err))
    }
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RuntimeError {}

/// Convenience result alias for the runtime crate.
pub type Result<T> = std::result::Result<T, RuntimeError>;
