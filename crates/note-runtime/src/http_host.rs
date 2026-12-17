//! Hosts the MCP HTTP server inside the desktop runtime.
//!
//! All start/stop coordination lives here: the configured token and write
//! mode are translated into [`note_mcp::http::HttpServerConfig`], failures are
//! captured as a readable [`HttpRuntimeStatus::error`] instead of panicking,
//! and stopping blocks until the listener/port is released.

use std::path::PathBuf;

use note_core::NoteService;
use note_core::config::McpWriteMode;
use note_mcp::http::{HttpServerConfig, HttpServerHandle, HttpTlsConfig};
use serde::{Deserialize, Serialize};

use crate::error::{Result, RuntimeError};
use crate::settings::{HttpSettings, validate_http_settings};

/// Observable state of the embedded HTTP MCP server.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HttpRuntimeStatus {
    pub running: bool,
    /// `"http"` or `"https"` while running.
    pub scheme: Option<String>,
    /// Actual bound socket address (`ip:port`; port reflects `port = 0` probing).
    pub bound_addr: Option<String>,
    /// Last start failure, if any. Cleared when the server is stopped or started.
    pub error: Option<String>,
}

impl HttpRuntimeStatus {
    pub fn stopped() -> Self {
        Self {
            running: false,
            scheme: None,
            bound_addr: None,
            error: None,
        }
    }

    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            running: false,
            scheme: None,
            bound_addr: None,
            error: Some(message.into()),
        }
    }
}

/// The subset of HTTP settings that requires the server to be restarted when
/// changed. Deliberately not `Debug` so the bearer token can never be logged.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct HttpLaunchSpec {
    enabled: bool,
    bind_addr: String,
    port: u16,
    write_enabled: bool,
    bearer_token: Option<String>,
    tls_cert_path: Option<String>,
    tls_key_path: Option<String>,
    allow_remote_without_tls: bool,
}

impl std::fmt::Debug for HttpLaunchSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the bearer token.
        f.debug_struct("HttpLaunchSpec")
            .field("enabled", &self.enabled)
            .field("bind_addr", &self.bind_addr)
            .field("port", &self.port)
            .field("write_enabled", &self.write_enabled)
            .field(
                "bearer_token",
                &self.bearer_token.as_ref().map(|_| "<redacted>"),
            )
            .field("tls_cert_path", &self.tls_cert_path)
            .field("tls_key_path", &self.tls_key_path)
            .field("allow_remote_without_tls", &self.allow_remote_without_tls)
            .finish()
    }
}

impl HttpLaunchSpec {
    pub fn from_settings(settings: &HttpSettings) -> Self {
        let trimmed = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(ToOwned::to_owned)
        };
        Self {
            enabled: settings.enabled,
            bind_addr: settings.bind_addr.trim().to_string(),
            port: settings.port,
            write_enabled: settings.write_enabled,
            bearer_token: settings.bearer_token.clone(),
            tls_cert_path: trimmed(&settings.tls_cert_path),
            tls_key_path: trimmed(&settings.tls_key_path),
            allow_remote_without_tls: settings.allow_remote_without_tls,
        }
    }
}

/// Translate settings into the transport config. Validation errors never
/// include the token. TLS must be a complete cert/key pair.
pub(crate) fn http_server_config(settings: &HttpSettings) -> Result<HttpServerConfig> {
    validate_http_settings(settings)?;
    let bearer_token = settings.bearer_token.clone().unwrap_or_default();
    let cert = settings
        .tls_cert_path
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let key = settings
        .tls_key_path
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let tls = match (cert, key) {
        (Some(cert), Some(key)) => Some(HttpTlsConfig {
            cert_path: PathBuf::from(cert),
            key_path: PathBuf::from(key),
        }),
        (None, None) => None,
        _ => {
            return Err(RuntimeError::new(
                "TLS 证书与私钥必须同时配置（tls_cert_path 与 tls_key_path）",
            ));
        }
    };
    let write_mode = if settings.write_enabled {
        McpWriteMode::ReadWrite
    } else {
        McpWriteMode::ReadOnly
    };
    Ok(HttpServerConfig {
        bind_addr: settings.bind_addr.trim().to_string(),
        port: settings.port,
        write_mode,
        bearer_token,
        tls,
        allow_remote_without_tls: settings.allow_remote_without_tls,
    })
}

/// Owns the optional running HTTP server handle and its status.
pub struct HttpHost {
    handle: Option<HttpServerHandle>,
    status: HttpRuntimeStatus,
}

impl Default for HttpHost {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpHost {
    pub fn new() -> Self {
        Self {
            handle: None,
            status: HttpRuntimeStatus::stopped(),
        }
    }

    pub fn status(&self) -> &HttpRuntimeStatus {
        &self.status
    }

    pub fn is_running(&self) -> bool {
        self.handle
            .as_ref()
            .is_some_and(|handle| handle.is_running())
    }

    pub fn local_addr(&self) -> Option<std::net::SocketAddr> {
        self.handle.as_ref().map(|handle| handle.local_addr())
    }

    /// Start the server with `settings`. Any previous handle is shut down
    /// first. On failure the status carries a readable error and no handle is
    /// left behind.
    pub(crate) fn start(
        &mut self,
        note: &NoteService,
        settings: &HttpSettings,
    ) -> Result<HttpRuntimeStatus> {
        self.shutdown_handle();
        match self.try_start(note, settings) {
            Ok(status) => {
                self.status = status.clone();
                Ok(status)
            }
            Err(err) => {
                self.status = HttpRuntimeStatus::failed(err.to_string());
                Err(err)
            }
        }
    }

    fn try_start(
        &mut self,
        note: &NoteService,
        settings: &HttpSettings,
    ) -> Result<HttpRuntimeStatus> {
        let config = http_server_config(settings)?;
        let scheme = if config.tls.is_some() {
            "https"
        } else {
            "http"
        };
        let handle = HttpServerHandle::start(note.clone(), config)
            .map_err(|err| RuntimeError::new(format!("启动 HTTP 服务失败：{err}")))?;
        let bound_addr = handle.local_addr().to_string();
        let running = handle.is_running();
        self.handle = Some(handle);
        Ok(HttpRuntimeStatus {
            running,
            scheme: Some(scheme.to_string()),
            bound_addr: Some(bound_addr),
            error: None,
        })
    }

    /// Stop the server (idempotent, blocks until the port is released) and
    /// reset status to stopped without error.
    pub fn stop(&mut self) {
        self.shutdown_handle();
        self.status = HttpRuntimeStatus::stopped();
    }

    /// Record a readable failure while no server is running (used after a
    /// failed settings update was rolled back to a stopped configuration).
    pub(crate) fn mark_failed(&mut self, message: impl Into<String>) {
        debug_assert!(self.handle.is_none());
        self.status = HttpRuntimeStatus::failed(message);
    }

    fn shutdown_handle(&mut self) {
        if let Some(handle) = self.handle.take() {
            // `shutdown` blocks until the server thread exits and the listener
            // is dropped, so the port is free when this returns.
            handle.shutdown();
        }
    }
}

impl Drop for HttpHost {
    fn drop(&mut self) {
        self.shutdown_handle();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{HttpSettings, validate_http_settings};

    #[test]
    fn config_mapping_defaults_to_read_only_loopback() {
        let settings = HttpSettings {
            enabled: true,
            bearer_token: Some("token-abc".into()),
            ..HttpSettings::default()
        };
        let config = http_server_config(&settings).unwrap();
        assert_eq!(config.bind_addr, "127.0.0.1");
        assert_eq!(config.port, 8790);
        assert_eq!(config.write_mode, McpWriteMode::ReadOnly);
        assert_eq!(config.bearer_token, "token-abc");
        assert!(config.tls.is_none());
        assert!(!config.allow_remote_without_tls);
    }

    #[test]
    fn config_mapping_write_mode_tls_and_flags() {
        let settings = HttpSettings {
            enabled: true,
            bind_addr: " 0.0.0.0 ".into(),
            port: 9000,
            write_enabled: true,
            bearer_token: Some("token-xyz".into()),
            tls_cert_path: Some(" /certs/cert.pem ".into()),
            tls_key_path: Some("/certs/key.pem".into()),
            allow_remote_without_tls: true,
        };
        let config = http_server_config(&settings).unwrap();
        assert_eq!(config.bind_addr, "0.0.0.0");
        assert_eq!(config.port, 9000);
        assert_eq!(config.write_mode, McpWriteMode::ReadWrite);
        assert_eq!(config.bearer_token, "token-xyz");
        let tls = config.tls.expect("tls configured");
        assert_eq!(tls.cert_path, PathBuf::from("/certs/cert.pem"));
        assert_eq!(tls.key_path, PathBuf::from("/certs/key.pem"));
        assert!(config.allow_remote_without_tls);

        let read_only = http_server_config(&HttpSettings {
            write_enabled: false,
            ..settings.clone()
        })
        .unwrap();
        assert_eq!(read_only.write_mode, McpWriteMode::ReadOnly);

        let allowed = http_server_config(&HttpSettings {
            tls_cert_path: None,
            tls_key_path: None,
            allow_remote_without_tls: true,
            ..settings
        })
        .unwrap();
        assert!(allowed.tls.is_none());
        assert!(allowed.allow_remote_without_tls);
    }

    #[test]
    fn config_rejects_bad_inputs_without_leaking_token() {
        let mut settings = HttpSettings {
            enabled: true,
            bearer_token: Some("very-secret-bearer-token-777".into()),
            port: 0,
            ..HttpSettings::default()
        };
        let err = http_server_config(&settings).unwrap_err().to_string();
        assert!(!err.contains("very-secret-bearer-token-777"), "{err}");
        assert!(err.contains("port"), "{err}");
        settings.port = 8790;
        assert!(http_server_config(&settings).is_ok());
        settings.bearer_token = None;
        let err = http_server_config(&settings).unwrap_err().to_string();
        assert!(err.contains("bearer_token"), "{err}");

        let mut tls_half = HttpSettings {
            enabled: true,
            bearer_token: Some("token".into()),
            tls_cert_path: Some("cert.pem".into()),
            ..HttpSettings::default()
        };
        let err = http_server_config(&tls_half).unwrap_err().to_string();
        assert!(err.contains("TLS"), "{err}");
        tls_half.tls_key_path = Some("key.pem".into());
        assert!(http_server_config(&tls_half).is_ok());

        let remote = HttpSettings {
            enabled: true,
            bearer_token: Some("token".into()),
            bind_addr: "0.0.0.0".into(),
            ..HttpSettings::default()
        };
        assert!(validate_http_settings(&remote).is_err());
        let err = http_server_config(&remote).unwrap_err().to_string();
        assert!(err.contains("TLS"), "{err}");
        assert!(!err.contains("token"), "{err}");
    }

    #[test]
    fn launch_spec_detects_effective_changes_but_ignores_bind_whitespace() {
        let base = HttpSettings {
            enabled: true,
            bearer_token: Some("secret".into()),
            ..HttpSettings::default()
        };
        let same = HttpSettings {
            bind_addr: " 127.0.0.1 ".into(),
            ..base.clone()
        };
        assert_eq!(
            HttpLaunchSpec::from_settings(&base),
            HttpLaunchSpec::from_settings(&same)
        );
        let rotated = HttpSettings {
            bearer_token: Some("secret2".into()),
            ..base.clone()
        };
        assert_ne!(
            HttpLaunchSpec::from_settings(&base),
            HttpLaunchSpec::from_settings(&rotated)
        );
        let writable = HttpSettings {
            write_enabled: true,
            ..base.clone()
        };
        assert_ne!(
            HttpLaunchSpec::from_settings(&base),
            HttpLaunchSpec::from_settings(&writable)
        );
        let tls = HttpSettings {
            tls_cert_path: Some("c".into()),
            tls_key_path: Some("k".into()),
            ..base.clone()
        };
        assert_ne!(
            HttpLaunchSpec::from_settings(&base),
            HttpLaunchSpec::from_settings(&tls)
        );
    }

    #[test]
    fn new_host_status_is_stopped() {
        let host = HttpHost::new();
        assert!(!host.is_running());
        assert_eq!(host.status(), &HttpRuntimeStatus::stopped());
        assert!(host.local_addr().is_none());
    }
}
