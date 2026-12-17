//! Desktop-hosted Streamable HTTP transport for the MCP server.
//!
//! The transport is a stateless single endpoint (`POST /mcp`) that requires a
//! bearer token and reuses [`crate::server::handle_message`] for all JSON-RPC
//! and tool semantics. Concurrent requests are coordinated by the vault locks
//! and revision checks inside `note-core`.

use std::net::{SocketAddr, TcpListener, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::header::{ALLOW, AUTHORIZATION, CONTENT_TYPE, WWW_AUTHENTICATE};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::Response;
use axum_server::Handle;
use axum_server::tls_rustls::RustlsConfig;
use note_core::NoteService;
use note_core::config::McpWriteMode;
use serde_json::{Value, json};
use tokio::runtime::Builder;

use crate::server::handle_message;

/// Requests larger than this are rejected with `413 Payload Too Large`.
const MAX_REQUEST_BODY_BYTES: usize = 2 * 1024 * 1024;
/// Upper bound for draining in-flight requests during shutdown.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);

/// PEM files used to serve HTTPS.
#[derive(Debug, Clone)]
pub struct HttpTlsConfig {
    /// PEM certificate chain.
    pub cert_path: PathBuf,
    /// PEM private key.
    pub key_path: PathBuf,
}

/// Configuration for the embedded HTTP MCP server.
#[derive(Clone)]
pub struct HttpServerConfig {
    /// Address to bind; defaults to `127.0.0.1` in callers. Port `0` picks an
    /// ephemeral port.
    pub bind_addr: String,
    pub port: u16,
    /// Default read-only when callers pass [`McpWriteMode::ReadOnly`].
    pub write_mode: McpWriteMode,
    /// Must be non-empty. Requests need `Authorization: Bearer <token>`.
    pub bearer_token: String,
    /// When set, serve HTTPS using these PEM files.
    pub tls: Option<HttpTlsConfig>,
    /// Explicitly allows non-loopback binding without TLS (for example behind
    /// a trusted TLS reverse proxy).
    pub allow_remote_without_tls: bool,
}

impl std::fmt::Debug for HttpServerConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpServerConfig")
            .field("bind_addr", &self.bind_addr)
            .field("port", &self.port)
            .field("write_mode", &self.write_mode)
            .field("bearer_token", &"<redacted>")
            .field("tls", &self.tls)
            .field("allow_remote_without_tls", &self.allow_remote_without_tls)
            .finish()
    }
}

/// Errors returned while starting the HTTP server.
#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    #[error("HTTP bearer token must not be empty")]
    EmptyBearerToken,
    #[error("invalid HTTP bind address: {0}")]
    InvalidBindAddress(String),
    #[error(
        "refusing to bind non-loopback address {0} without TLS; configure TLS or explicitly allow remote without TLS"
    )]
    InsecureNonLoopback(String),
    #[error("TLS configuration failed: {0}")]
    Tls(String),
    #[error("failed to bind HTTP listener: {0}")]
    Bind(String),
    #[error("failed to start HTTP server thread: {0}")]
    Thread(String),
    #[error("HTTP server runtime error: {0}")]
    Runtime(String),
}

/// Handle to a running HTTP MCP server.
///
/// Clones share the same server. Dropping the last clone or calling
/// [`HttpServerHandle::shutdown`] stops the server and waits for the listener
/// to be released.
#[derive(Debug, Clone)]
pub struct HttpServerHandle {
    inner: Arc<ServerInner>,
}

#[derive(Debug)]
struct ServerInner {
    local_addr: SocketAddr,
    running: Arc<AtomicBool>,
    handle: Handle<SocketAddr>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl ServerInner {
    fn stop(&self) {
        self.handle.graceful_shutdown(Some(SHUTDOWN_GRACE));
        let join = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take();
        match join {
            Some(join) => {
                let _ = join.join();
            }
            None => {
                while self.running.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(1));
                }
            }
        }
        self.running.store(false, Ordering::SeqCst);
    }
}

impl Drop for ServerInner {
    fn drop(&mut self) {
        self.stop();
    }
}

impl HttpServerHandle {
    /// Synchronously start the HTTP server and wait until the listener is
    /// ready. Validation and TLS loading happen before the port is bound.
    pub fn start(note: NoteService, config: HttpServerConfig) -> Result<Self, HttpError> {
        if config.bearer_token.trim().is_empty() {
            return Err(HttpError::EmptyBearerToken);
        }
        let addrs = resolve_bind_addrs(&config.bind_addr, config.port)?;
        let loopback_only = addrs.iter().all(|addr| addr.ip().is_loopback());
        if !loopback_only && config.tls.is_none() && !config.allow_remote_without_tls {
            return Err(HttpError::InsecureNonLoopback(config.bind_addr.clone()));
        }

        let state = AppState {
            note,
            write_mode: config.write_mode,
            bearer_token: Arc::from(config.bearer_token.as_bytes()),
        };
        let app = router(state);
        let tls = config.tls.clone();
        let running = Arc::new(AtomicBool::new(true));
        let thread_running = Arc::clone(&running);
        let handle: Handle<SocketAddr> = Handle::new();
        let thread_handle = handle.clone();
        let (ready_tx, ready_rx) =
            std::sync::mpsc::sync_channel::<Result<SocketAddr, HttpError>>(1);

        let spawn_result = thread::Builder::new()
            .name("note-mcp-http".to_string())
            .spawn(move || {
                struct RunningGuard(Arc<AtomicBool>);
                impl Drop for RunningGuard {
                    fn drop(&mut self) {
                        self.0.store(false, Ordering::SeqCst);
                    }
                }
                let _running_guard = RunningGuard(thread_running);

                let runtime = match Builder::new_multi_thread()
                    .worker_threads(2)
                    .thread_name("note-mcp-http-worker")
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(err) => {
                        let _ = ready_tx.send(Err(HttpError::Runtime(err.to_string())));
                        return;
                    }
                };

                let tls_config = match tls {
                    Some(tls) => match runtime
                        .block_on(RustlsConfig::from_pem_file(&tls.cert_path, &tls.key_path))
                    {
                        Ok(config) => Some(config),
                        Err(err) => {
                            let _ = ready_tx.send(Err(HttpError::Tls(err.to_string())));
                            return;
                        }
                    },
                    None => None,
                };

                let listener = match bind_listener(&addrs) {
                    Ok(listener) => listener,
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                        return;
                    }
                };
                let local_addr = match listener.local_addr() {
                    Ok(addr) => addr,
                    Err(err) => {
                        let _ = ready_tx.send(Err(HttpError::Bind(err.to_string())));
                        return;
                    }
                };

                if let Some(tls_config) = tls_config {
                    let server = {
                        let _entered = runtime.enter();
                        match axum_server::from_tcp_rustls(listener, tls_config) {
                            Ok(server) => server,
                            Err(err) => {
                                let _ = ready_tx.send(Err(HttpError::Bind(err.to_string())));
                                return;
                            }
                        }
                    };
                    if ready_tx.send(Ok(local_addr)).is_err() {
                        return;
                    }
                    let _ = runtime
                        .block_on(server.handle(thread_handle).serve(app.into_make_service()));
                } else {
                    let server = {
                        let _entered = runtime.enter();
                        match axum_server::from_tcp(listener) {
                            Ok(server) => server,
                            Err(err) => {
                                let _ = ready_tx.send(Err(HttpError::Bind(err.to_string())));
                                return;
                            }
                        }
                    };
                    if ready_tx.send(Ok(local_addr)).is_err() {
                        return;
                    }
                    let _ = runtime
                        .block_on(server.handle(thread_handle).serve(app.into_make_service()));
                }
            });

        let join = match spawn_result {
            Ok(join) => join,
            Err(err) => {
                running.store(false, Ordering::SeqCst);
                return Err(HttpError::Thread(err.to_string()));
            }
        };
        let local_addr = match ready_rx.recv() {
            Ok(Ok(addr)) => addr,
            Ok(Err(err)) => {
                let _ = join.join();
                return Err(err);
            }
            Err(_) => {
                let _ = join.join();
                return Err(HttpError::Runtime(
                    "HTTP server thread exited before startup".to_string(),
                ));
            }
        };
        Ok(Self {
            inner: Arc::new(ServerInner {
                local_addr,
                running,
                handle,
                thread: Mutex::new(Some(join)),
            }),
        })
    }

    /// Actual bound socket address (with the assigned port when port `0` was
    /// requested).
    pub fn local_addr(&self) -> SocketAddr {
        self.inner.local_addr
    }

    pub fn is_running(&self) -> bool {
        self.inner.running.load(Ordering::SeqCst)
    }

    /// Stop the server, close the listener and wait until the port is
    /// released. Calling this is idempotent.
    pub fn shutdown(self) {
        self.inner.stop();
    }
}

#[derive(Clone)]
struct AppState {
    note: NoteService,
    write_mode: McpWriteMode,
    bearer_token: Arc<[u8]>,
}

fn router(state: AppState) -> Router {
    Router::new().fallback(handle_request).with_state(state)
}

async fn handle_request(State(state): State<AppState>, request: Request) -> Response {
    if !is_authorized(request.headers(), &state.bearer_token) {
        return unauthorized_response();
    }
    if request.uri().path() != "/mcp" {
        return rpc_http_error(StatusCode::NOT_FOUND, -32601, "Not found");
    }
    if request.method() != Method::POST {
        let mut response = rpc_http_error(
            StatusCode::METHOD_NOT_ALLOWED,
            -32600,
            "Method not allowed: use POST /mcp",
        );
        response
            .headers_mut()
            .insert(ALLOW, HeaderValue::from_static("POST"));
        return response;
    }
    if !is_json_content_type(request.headers()) {
        return rpc_http_error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            -32600,
            "Unsupported Media Type: expected application/json",
        );
    }
    process_post(state, request).await
}

async fn process_post(state: AppState, request: Request) -> Response {
    let bytes = match to_bytes(request.into_body(), MAX_REQUEST_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return rpc_http_error(StatusCode::PAYLOAD_TOO_LARGE, -32600, "Payload too large");
        }
    };
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return rpc_http_error(
            StatusCode::BAD_REQUEST,
            -32700,
            "Parse error: message is not valid JSON",
        );
    };
    let parsed: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => {
            return rpc_http_error(
                StatusCode::BAD_REQUEST,
                -32700,
                "Parse error: message is not valid JSON",
            );
        }
    };
    if is_jsonrpc_response(&parsed) {
        return accepted_empty();
    }

    let note = state.note.clone();
    let write_mode = state.write_mode;
    let owned = text.to_owned();
    match tokio::task::spawn_blocking(move || handle_message(&note, write_mode, &owned)).await {
        Ok(Some(response)) => json_response(StatusCode::OK, &response),
        Ok(None) => accepted_empty(),
        Err(_) => rpc_http_error(StatusCode::INTERNAL_SERVER_ERROR, -32603, "Internal error"),
    }
}

fn is_jsonrpc_response(value: &Value) -> bool {
    value.as_object().is_some_and(|object| {
        !object.contains_key("method")
            && (object.contains_key("result") || object.contains_key("error"))
    })
}

fn is_authorized(headers: &HeaderMap, expected: &[u8]) -> bool {
    let Some(value) = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let Some((scheme, credentials)) = value.split_once(' ') else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("Bearer") || credentials.is_empty() {
        return false;
    }
    constant_time_eq(credentials.as_bytes(), expected)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut difference = 0u8;
    for (left, right) in a.iter().zip(b.iter()) {
        difference |= left ^ right;
    }
    std::hint::black_box(difference) == 0
}

fn is_json_content_type(headers: &HeaderMap) -> bool {
    let Some(value) = headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    value
        .split(';')
        .next()
        .map(str::trim)
        .is_some_and(|essence| essence.eq_ignore_ascii_case("application/json"))
}

fn unauthorized_response() -> Response {
    let mut response = rpc_http_error(StatusCode::UNAUTHORIZED, -32001, "Unauthorized");
    response
        .headers_mut()
        .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
    response
}

fn accepted_empty() -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::ACCEPTED;
    response
}

fn rpc_http_error(status: StatusCode, code: i64, message: &'static str) -> Response {
    json_response(
        status,
        &json!({
            "jsonrpc": "2.0",
            "id": Value::Null,
            "error": { "code": code, "message": message }
        }),
    )
}

fn json_response(status: StatusCode, value: &Value) -> Response {
    let bytes = serde_json::to_vec(value).unwrap_or_else(|_| {
        br#"{"jsonrpc":"2.0","id":null,"error":{"code":-32603,"message":"Internal error"}}"#
            .to_vec()
    });
    let mut response = Response::new(Body::from(bytes));
    *response.status_mut() = status;
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    response
}

fn resolve_bind_addrs(bind_addr: &str, port: u16) -> Result<Vec<SocketAddr>, HttpError> {
    let trimmed = bind_addr.trim();
    if trimmed.is_empty() {
        return Err(HttpError::InvalidBindAddress(
            "bind address is empty".to_string(),
        ));
    }
    let host = trimmed
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(trimmed);
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let mut addrs: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|err| HttpError::InvalidBindAddress(format!("{bind_addr}: {err}")))?
        .collect();
    if addrs.is_empty() {
        return Err(HttpError::InvalidBindAddress(format!(
            "{bind_addr}: resolved to no addresses"
        )));
    }
    addrs.sort_by_key(|addr| !addr.is_ipv4());
    addrs.dedup();
    Ok(addrs)
}

fn bind_listener(addrs: &[SocketAddr]) -> Result<TcpListener, HttpError> {
    let mut last_error = None;
    for addr in addrs {
        match TcpListener::bind(addr) {
            Ok(listener) => return Ok(listener),
            Err(err) => last_error = Some((*addr, err)),
        }
    }
    match last_error {
        Some((addr, err)) => Err(HttpError::Bind(format!("{addr}: {err}"))),
        None => Err(HttpError::Bind("no bind address resolved".to_string())),
    }
}
