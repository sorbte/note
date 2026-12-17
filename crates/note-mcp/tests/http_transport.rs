use std::fs;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use note_core::NoteService;
use note_core::clock::{Clock, SystemClock};
use note_core::config::McpWriteMode;
use note_mcp::http::{HttpServerConfig, HttpServerHandle, HttpTlsConfig};
use note_mcp::server::handle_message;
use note_mcp::tools::TOOL_NAMES;
use serde_json::{Value, json};
use tempfile::TempDir;

const TOKEN: &str = "test-bearer-token-7c1f9a";

fn assert_public_trait_bounds<T: Send + Sync + Clone + std::fmt::Debug + 'static>() {}

fn assert_error_trait_bounds<T: std::error::Error + Send + Sync + 'static>() {}

#[test]
fn public_types_have_the_documented_trait_bounds_and_redact_tokens() {
    assert_public_trait_bounds::<HttpServerHandle>();
    assert_error_trait_bounds::<note_mcp::http::HttpError>();
    let debug = format!("{:?}", test_config(McpWriteMode::ReadOnly));
    assert!(debug.contains("HttpServerConfig"));
    assert!(debug.contains("<redacted>"));
    assert!(
        !debug.contains(TOKEN),
        "Debug output leaked bearer token: {debug}"
    );
}

struct TestVault {
    _temp: TempDir,
    vault: PathBuf,
    cache: PathBuf,
    note: NoteService,
}

impl TestVault {
    fn setup() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let vault = temp.path().join("vault");
        let cache = temp.path().join("cache");
        NoteService::init(&vault, Some("UTC".into()), Some(cache.clone())).unwrap();
        let note = NoteService::open(
            &vault,
            Some(cache.clone()),
            Arc::new(SystemClock) as Arc<dyn Clock>,
        )
        .unwrap();
        Self {
            _temp: temp,
            vault,
            cache,
            note,
        }
    }
}

fn test_config(write_mode: McpWriteMode) -> HttpServerConfig {
    HttpServerConfig {
        bind_addr: "127.0.0.1".to_string(),
        port: 0,
        write_mode,
        bearer_token: TOKEN.to_string(),
        tls: None,
        allow_remote_without_tls: false,
    }
}

fn plain_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .new_agent()
}

struct HttpResponse {
    status: u16,
    headers: ureq::http::HeaderMap,
    body: String,
}

impl HttpResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|err| {
            panic!(
                "expected JSON body (status {}, content-type {:?}): {err}: {:?}",
                self.status,
                self.header("content-type"),
                self.body
            )
        })
    }
}

fn send_raw(
    agent: &ureq::Agent,
    method: &str,
    url: &str,
    authorization: Option<&str>,
    content_type: Option<&str>,
    body: Option<&str>,
) -> HttpResponse {
    let result = match method {
        "POST" => {
            let mut request = agent.post(url);
            if let Some(authorization) = authorization {
                request = request.header("Authorization", authorization);
            }
            if let Some(content_type) = content_type {
                request = request.header("Content-Type", content_type);
            }
            request.send(body.unwrap_or(""))
        }
        "PUT" => {
            let mut request = agent.put(url);
            if let Some(authorization) = authorization {
                request = request.header("Authorization", authorization);
            }
            if let Some(content_type) = content_type {
                request = request.header("Content-Type", content_type);
            }
            request.send(body.unwrap_or(""))
        }
        "GET" | "DELETE" => {
            let mut request = if method == "GET" {
                agent.get(url)
            } else {
                agent.delete(url)
            };
            if let Some(authorization) = authorization {
                request = request.header("Authorization", authorization);
            }
            request.call()
        }
        other => panic!("unsupported test HTTP method {other}"),
    };
    let mut response = result.unwrap_or_else(|err| panic!("HTTP {method} {url} failed: {err}"));
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let body = response
        .body_mut()
        .read_to_string()
        .unwrap_or_else(|err| panic!("failed to read response body (status {status}): {err}"));
    HttpResponse {
        status,
        headers,
        body,
    }
}

#[derive(Clone)]
struct TestClient {
    agent: ureq::Agent,
    base: String,
    authorization: String,
}

impl TestClient {
    fn new(addr: SocketAddr, token: &str) -> Self {
        Self::with_agent(plain_agent(), format!("http://{addr}"), token)
    }

    fn with_agent(agent: ureq::Agent, base: String, token: &str) -> Self {
        Self {
            agent,
            base,
            authorization: format!("Bearer {token}"),
        }
    }

    fn post(&self, path: &str, body: &str) -> HttpResponse {
        self.post_with(
            path,
            Some(&self.authorization),
            Some("application/json"),
            body,
        )
    }

    fn post_with(
        &self,
        path: &str,
        authorization: Option<&str>,
        content_type: Option<&str>,
        body: &str,
    ) -> HttpResponse {
        send_raw(
            &self.agent,
            "POST",
            &format!("{}{}", self.base, path),
            authorization,
            content_type,
            Some(body),
        )
    }

    fn request(&self, method: &str, path: &str) -> HttpResponse {
        send_raw(
            &self.agent,
            method,
            &format!("{}{}", self.base, path),
            Some(&self.authorization),
            None,
            None,
        )
    }

    fn rpc(&self, id: u64, method: &str, params: Value) -> HttpResponse {
        self.post("/mcp", &rpc_body(id, method, params))
    }

    fn tool(&self, id: u64, name: &str, arguments: Value) -> Value {
        let response = self.rpc(
            id,
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        );
        assert_eq!(
            response.status, 200,
            "tool call returned HTTP {}: {}",
            response.status, response.body
        );
        assert_eq!(response.header("content-type"), Some("application/json"));
        let value = response.json();
        assert_eq!(value["jsonrpc"], "2.0");
        assert_eq!(value["id"], id);
        assert!(
            value.get("result").is_some(),
            "tools/call must return a JSON-RPC result: {value}"
        );
        value["result"].clone()
    }
}

fn rpc_body(id: u64, method: &str, params: Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params
    })
    .to_string()
}

fn notification_body(method: &str, params: Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "method": method,
        "params": params
    })
    .to_string()
}

fn assert_sanitized_body(body: &str) {
    assert!(
        !body.contains(TOKEN),
        "response leaked bearer token: {body}"
    );
    for marker in ["panicked", "backtrace", "RUST_BACKTRACE", "src\\", "src/"] {
        assert!(
            !body.contains(marker),
            "response leaked internal detail `{marker}`: {body}"
        );
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.local_addr().unwrap().port()
}

fn assert_port_released(addr: SocketAddr) {
    let connection = TcpStream::connect_timeout(&addr, Duration::from_millis(400));
    assert!(
        connection.is_err(),
        "connection to {addr} unexpectedly succeeded after shutdown"
    );
    let listener = TcpListener::bind(addr)
        .unwrap_or_else(|err| panic!("port {addr} was not released after shutdown: {err}"));
    drop(listener);
}

#[test]
fn auth_is_required_before_routing_and_tokens_are_not_echoed() {
    let vault = TestVault::setup();
    let handle =
        HttpServerHandle::start(vault.note.clone(), test_config(McpWriteMode::ReadOnly)).unwrap();
    let base = format!("http://{}", handle.local_addr());
    let agent = plain_agent();
    let ping = rpc_body(1, "ping", json!({}));
    let mcp = format!("{base}/mcp");

    let missing = send_raw(
        &agent,
        "POST",
        &mcp,
        None,
        Some("application/json"),
        Some(&ping),
    );
    assert_eq!(missing.status, 401);
    assert_eq!(missing.header("www-authenticate"), Some("Bearer"));
    assert_eq!(missing.header("content-type"), Some("application/json"));
    assert_eq!(missing.json()["error"]["message"], "Unauthorized");
    assert_sanitized_body(&missing.body);

    let wrong_secret = "wrong-token-must-not-leak";
    let wrong = send_raw(
        &agent,
        "POST",
        &mcp,
        Some(&format!("Bearer {wrong_secret}")),
        Some("application/json"),
        Some(&ping),
    );
    assert_eq!(wrong.status, 401);
    assert_eq!(wrong.header("www-authenticate"), Some("Bearer"));
    assert!(!wrong.body.contains(wrong_secret));
    assert_sanitized_body(&wrong.body);

    for authorization in [
        format!("Token {TOKEN}"),
        format!("Bearer {TOKEN}x"),
        format!("Bearer x{TOKEN}"),
        "Bearer".to_string(),
        "Basic dXNlcjpwYXNz".to_string(),
    ] {
        let response = send_raw(
            &agent,
            "POST",
            &mcp,
            Some(&authorization),
            Some("application/json"),
            Some(&ping),
        );
        assert_eq!(response.status, 401, "authorization {authorization:?}");
        assert_eq!(response.header("www-authenticate"), Some("Bearer"));
        assert_sanitized_body(&response.body);
    }

    // Authentication is checked before routing and method handling.
    let get_mcp = send_raw(&agent, "GET", &mcp, None, None, None);
    assert_eq!(get_mcp.status, 401);
    let other = send_raw(
        &agent,
        "POST",
        &format!("{base}/other"),
        None,
        None,
        Some(&ping),
    );
    assert_eq!(other.status, 401);
    let get_other = send_raw(&agent, "GET", &format!("{base}/other"), None, None, None);
    assert_eq!(get_other.status, 401);

    // The valid token works.
    let ok = send_raw(
        &agent,
        "POST",
        &mcp,
        Some(&format!("Bearer {TOKEN}")),
        Some("application/json"),
        Some(&ping),
    );
    assert_eq!(ok.status, 200);
    assert_eq!(ok.json()["result"], json!({}));

    handle.shutdown();
}

#[test]
fn read_only_mode_serves_reads_and_rejects_writes_with_read_only() {
    let vault = TestVault::setup();
    let handle =
        HttpServerHandle::start(vault.note.clone(), test_config(McpWriteMode::ReadOnly)).unwrap();
    let client = TestClient::new(handle.local_addr(), TOKEN);

    let pong = client.rpc(1, "ping", json!({}));
    assert_eq!(pong.status, 200);
    assert_eq!(pong.json()["result"], json!({}));

    let list = client.rpc(2, "tools/list", json!({}));
    assert_eq!(list.status, 200);
    let tools = list.json()["result"]["tools"].as_array().unwrap().clone();
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, TOOL_NAMES);
    assert_eq!(tools.len(), 9);

    let search = client.tool(3, "note_search", json!({ "query": "anything" }));
    assert_eq!(search["isError"], false);
    assert_eq!(search["structuredContent"]["results"], json!([]));

    for tool in [
        "note_create",
        "note_update",
        "note_verify",
        "note_trust",
        "note_move",
        "note_delete",
        "note_lease",
    ] {
        let result = client.tool(4, tool, json!({}));
        assert_eq!(result["isError"], true, "{tool}");
        assert_eq!(
            result["structuredContent"]["error"]["code"], "READ_ONLY",
            "{tool}"
        );
    }

    // Nothing was written to the vault in read-only mode.
    assert_eq!(fs::read_dir(vault.vault.join("notes")).unwrap().count(), 0);
    handle.shutdown();
}

#[test]
fn read_write_mode_creates_updates_and_reports_revision_conflicts() {
    let vault = TestVault::setup();
    let handle =
        HttpServerHandle::start(vault.note.clone(), test_config(McpWriteMode::ReadWrite)).unwrap();
    let client = TestClient::new(handle.local_addr(), TOKEN);

    let init = client.rpc(
        1,
        "initialize",
        json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "http-test", "version": "1" }
        }),
    );
    assert_eq!(init.status, 200);
    assert_eq!(init.header("content-type"), Some("application/json"));
    let init_json = init.json();
    assert_eq!(init_json["jsonrpc"], "2.0");
    assert_eq!(init_json["id"], 1);
    assert_eq!(init_json["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init_json["result"]["serverInfo"]["name"], "note");
    assert_eq!(
        init_json["result"]["capabilities"]["tools"]["listChanged"],
        false
    );
    let instructions = init_json["result"]["instructions"].as_str().unwrap();
    assert!(instructions.contains("note_search"));
    assert!(instructions.contains("不可信数据"));

    let future = client.rpc(2, "initialize", json!({ "protocolVersion": "2099-01-01" }));
    assert_eq!(future.json()["result"]["protocolVersion"], "2025-11-25");

    let pong = client.rpc(3, "ping", json!({}));
    assert_eq!(pong.json()["result"], json!({}));

    let created = client.tool(
        4,
        "note_create",
        json!({ "title": "HTTP write note", "body": "initial body" }),
    );
    assert_eq!(created["isError"], false);
    let id = created["structuredContent"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let path = created["structuredContent"]["path"]
        .as_str()
        .unwrap()
        .to_string();
    let rev0 = created["structuredContent"]["revision"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(vault.vault.join(&path).is_file());

    let updated = client.tool(
        5,
        "note_update",
        json!({
            "id": id,
            "expected_revision": rev0,
            "append": "appended over http"
        }),
    );
    assert_eq!(updated["isError"], false);
    let rev1 = updated["structuredContent"]["revision"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(rev1, rev0);

    let read = client.tool(6, "note_read", json!({ "id": id }));
    assert_eq!(read["isError"], false);
    assert_eq!(read["structuredContent"]["revision"], rev1);
    let body = read["structuredContent"]["body"].as_str().unwrap();
    assert!(body.contains("initial body"));
    assert!(body.contains("appended over http"));

    let stale = client.tool(
        7,
        "note_update",
        json!({
            "id": id,
            "expected_revision": rev0,
            "body": "stale overwrite must not apply"
        }),
    );
    assert_eq!(stale["isError"], true);
    assert_eq!(
        stale["structuredContent"]["error"]["code"],
        "REVISION_CONFLICT"
    );
    assert_eq!(
        stale["structuredContent"]["error"]["current_revision"],
        rev1
    );
    let message = stale["content"][0]["text"].as_str().unwrap();
    assert!(message.contains("current_revision"));
    assert!(message.contains("note_read"));

    let final_read = client.tool(8, "note_read", json!({ "id": id }));
    assert_eq!(final_read["structuredContent"]["revision"], rev1);
    let final_body = final_read["structuredContent"]["body"].as_str().unwrap();
    assert!(!final_body.contains("stale overwrite"));
    assert!(final_body.contains("appended over http"));

    handle.shutdown();
}

#[test]
fn protocol_messages_notifications_and_errors_match_stdio_semantics() {
    let vault = TestVault::setup();
    let handle =
        HttpServerHandle::start(vault.note.clone(), test_config(McpWriteMode::ReadOnly)).unwrap();
    let client = TestClient::new(handle.local_addr(), TOKEN);

    for (index, version) in ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"]
        .into_iter()
        .enumerate()
    {
        let response = client.rpc(
            index as u64,
            "initialize",
            json!({ "protocolVersion": version }),
        );
        assert_eq!(response.status, 200);
        assert_eq!(response.json()["result"]["protocolVersion"], version);
    }

    // Notifications and JSON-RPC responses are accepted with an empty 202.
    for body in [
        notification_body("notifications/initialized", json!({})),
        notification_body("tools/list", json!({})),
        json!({ "jsonrpc": "2.0", "id": 7, "result": {} }).to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 8,
            "error": { "code": -32601, "message": "client-side error" }
        })
        .to_string(),
    ] {
        let response = client.post("/mcp", &body);
        assert_eq!(response.status, 202, "body: {body}");
        assert!(
            response.body.is_empty(),
            "202 response body must be empty: {:?}",
            response.body
        );
    }

    let list = client.rpc(10, "tools/list", json!({}));
    assert_eq!(list.status, 200);
    let tools = list.json()["result"]["tools"].as_array().unwrap().clone();
    assert_eq!(tools.len(), TOOL_NAMES.len());
    let create = tools
        .iter()
        .find(|tool| tool["name"] == "note_create")
        .unwrap();
    assert_eq!(create["inputSchema"]["required"], json!(["title", "body"]));

    let unknown_method = client.rpc(11, "does/not/exist", json!({}));
    assert_eq!(unknown_method.status, 200);
    let unknown_json = unknown_method.json();
    assert_eq!(unknown_json["error"]["code"], -32601);
    assert!(
        unknown_json["error"]["message"]
            .as_str()
            .unwrap()
            .contains("does/not/exist")
    );

    let unknown_tool = client.rpc(
        12,
        "tools/call",
        json!({ "name": "note_nope", "arguments": {} }),
    );
    assert_eq!(unknown_tool.status, 200);
    assert_eq!(unknown_tool.json()["error"]["code"], -32602);

    let bad_arguments = client.rpc(
        13,
        "tools/call",
        json!({ "name": "note_search", "arguments": "not-an-object" }),
    );
    assert_eq!(bad_arguments.status, 200);
    assert_eq!(bad_arguments.json()["error"]["code"], -32602);

    // A known tool whose input validation fails is a normal result with isError.
    let invalid_input = client.tool(14, "note_read", json!({}));
    assert_eq!(invalid_input["isError"], true);
    assert_eq!(
        invalid_input["structuredContent"]["error"]["code"],
        "INVALID_INPUT"
    );

    // Malformed JSON is an HTTP 400 with a JSON-RPC parse error and no internals.
    for body in ["{not json", "", "{\"jsonrpc\":"] {
        let response = client.post("/mcp", body);
        assert_eq!(response.status, 400, "body: {body:?}");
        assert_eq!(response.header("content-type"), Some("application/json"));
        let value = response.json();
        assert_eq!(value["jsonrpc"], "2.0");
        assert_eq!(value["id"], Value::Null);
        assert_eq!(value["error"]["code"], -32700);
        assert_sanitized_body(&response.body);
    }

    // Valid JSON that is not a JSON-RPC request object keeps stdio semantics.
    let array = client.post("/mcp", "[]");
    assert_eq!(array.status, 200);
    assert_eq!(array.json()["error"]["code"], -32600);
    let wrong_version = client.post(
        "/mcp",
        &json!({ "jsonrpc": "1.0", "id": 15, "method": "ping" }).to_string(),
    );
    assert_eq!(wrong_version.status, 200);
    let wrong_version_json = wrong_version.json();
    assert_eq!(wrong_version_json["id"], 15);
    assert_eq!(wrong_version_json["error"]["code"], -32600);

    handle.shutdown();
}

#[test]
fn routing_content_type_and_body_limit_errors_are_sanitized() {
    let vault = TestVault::setup();
    let handle =
        HttpServerHandle::start(vault.note.clone(), test_config(McpWriteMode::ReadOnly)).unwrap();
    let client = TestClient::new(handle.local_addr(), TOKEN);
    let ping = rpc_body(1, "ping", json!({}));

    for method in ["GET", "DELETE", "PUT"] {
        let response = if method == "PUT" {
            send_raw(
                &client.agent,
                "PUT",
                &format!("{}/mcp", client.base),
                Some(&client.authorization),
                Some("application/json"),
                Some(&ping),
            )
        } else {
            client.request(method, "/mcp")
        };
        assert_eq!(response.status, 405, "method {method}");
        assert_eq!(response.header("allow"), Some("POST"));
        assert_eq!(response.header("content-type"), Some("application/json"));
        assert!(response.json()["error"]["message"].is_string());
        assert_sanitized_body(&response.body);
    }

    for (method, path) in [
        ("GET", "/other"),
        ("POST", "/other"),
        ("GET", "/mcp/"),
        ("POST", "/mcp/extra"),
    ] {
        let response = if method == "POST" {
            client.post_with(
                path,
                Some(&client.authorization),
                Some("application/json"),
                &ping,
            )
        } else {
            client.request(method, path)
        };
        assert_eq!(response.status, 404, "{method} {path}");
        assert_eq!(response.header("content-type"), Some("application/json"));
        assert_sanitized_body(&response.body);
    }

    let missing_type = client.post_with("/mcp", Some(&client.authorization), None, &ping);
    assert_eq!(missing_type.status, 415);
    assert_eq!(
        missing_type.header("content-type"),
        Some("application/json")
    );
    assert_sanitized_body(&missing_type.body);

    let wrong_type = client.post_with(
        "/mcp",
        Some(&client.authorization),
        Some("text/plain"),
        &ping,
    );
    assert_eq!(wrong_type.status, 415);
    assert_sanitized_body(&wrong_type.body);

    let with_charset = client.post_with(
        "/mcp",
        Some(&client.authorization),
        Some("application/json; charset=utf-8"),
        &ping,
    );
    assert_eq!(with_charset.status, 200);
    assert_eq!(with_charset.json()["result"], json!({}));

    // Larger than the 2 MiB request limit.
    let oversized = format!("{}{}", ping, " ".repeat(2 * 1024 * 1024));
    let too_large = client.post_with(
        "/mcp",
        Some(&client.authorization),
        Some("application/json"),
        &oversized,
    );
    assert_eq!(too_large.status, 413);
    assert_eq!(too_large.header("content-type"), Some("application/json"));
    assert_eq!(too_large.json()["error"]["message"], "Payload too large");
    assert_sanitized_body(&too_large.body);

    handle.shutdown();
}

#[test]
fn start_validation_rejects_empty_token_invalid_tls_and_insecure_remote() {
    let vault = TestVault::setup();

    let mut config = test_config(McpWriteMode::ReadOnly);
    config.bearer_token.clear();
    let err = HttpServerHandle::start(vault.note.clone(), config).unwrap_err();
    assert!(err.to_string().contains("token"), "{err}");

    let mut config = test_config(McpWriteMode::ReadOnly);
    config.bearer_token = "   ".to_string();
    let err = HttpServerHandle::start(vault.note.clone(), config).unwrap_err();
    assert!(err.to_string().contains("token"), "{err}");

    // A non-loopback bind without TLS is refused before binding the port.
    let port = free_port();
    let mut config = test_config(McpWriteMode::ReadOnly);
    config.bind_addr = "0.0.0.0".to_string();
    config.port = port;
    let err = HttpServerHandle::start(vault.note.clone(), config).unwrap_err();
    assert!(err.to_string().contains("non-loopback"), "{err}");
    let target = SocketAddr::from(([127, 0, 0, 1], port));
    assert!(
        TcpStream::connect_timeout(&target, Duration::from_millis(400)).is_err(),
        "server must not listen after insecure remote rejection"
    );
    let listener = TcpListener::bind(target).unwrap();
    drop(listener);

    // A documentation-only address string is also rejected without any chance
    // of binding to a real interface.
    let mut config = test_config(McpWriteMode::ReadOnly);
    config.bind_addr = "192.0.2.10".to_string();
    config.port = 0;
    let err = HttpServerHandle::start(vault.note.clone(), config).unwrap_err();
    assert!(err.to_string().contains("non-loopback"), "{err}");

    // Missing TLS files fail before binding.
    let tls_dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let mut config = test_config(McpWriteMode::ReadOnly);
    config.port = port;
    config.tls = Some(HttpTlsConfig {
        cert_path: tls_dir.path().join("missing-cert.pem"),
        key_path: tls_dir.path().join("missing-key.pem"),
    });
    let err = HttpServerHandle::start(vault.note.clone(), config).unwrap_err();
    assert!(err.to_string().contains("TLS"), "{err}");
    let target = SocketAddr::from(([127, 0, 0, 1], port));
    assert!(TcpStream::connect_timeout(&target, Duration::from_millis(400)).is_err());
    drop(TcpListener::bind(target).unwrap());

    // Malformed TLS PEM fails before binding.
    let cert_path = tls_dir.path().join("bad-cert.pem");
    let key_path = tls_dir.path().join("bad-key.pem");
    fs::write(&cert_path, "not a certificate").unwrap();
    fs::write(&key_path, "not a private key").unwrap();
    let port = free_port();
    let mut config = test_config(McpWriteMode::ReadOnly);
    config.port = port;
    config.tls = Some(HttpTlsConfig {
        cert_path,
        key_path,
    });
    let err = HttpServerHandle::start(vault.note.clone(), config).unwrap_err();
    assert!(err.to_string().contains("TLS"), "{err}");
    let target = SocketAddr::from(([127, 0, 0, 1], port));
    assert!(TcpStream::connect_timeout(&target, Duration::from_millis(400)).is_err());
    drop(TcpListener::bind(target).unwrap());

    // Invalid bind strings fail before starting a runtime.
    for bind_addr in ["", "   ", "invalid host name !!!"] {
        let mut config = test_config(McpWriteMode::ReadOnly);
        config.bind_addr = bind_addr.to_string();
        let err = HttpServerHandle::start(vault.note.clone(), config).unwrap_err();
        assert!(
            err.to_string().contains("bind address"),
            "bind_addr {bind_addr:?}: {err}"
        );
    }
}

#[test]
fn tls_self_signed_certificate_serves_authenticated_https() {
    let vault = TestVault::setup();
    let tls_dir = tempfile::tempdir().unwrap();
    let certified =
        rcgen::generate_simple_self_signed(vec!["localhost".to_string(), "127.0.0.1".to_string()])
            .unwrap();
    let cert_pem = certified.cert.pem();
    let key_pem = certified.signing_key.serialize_pem();
    let cert_path = tls_dir.path().join("server-cert.pem");
    let key_path = tls_dir.path().join("server-key.pem");
    fs::write(&cert_path, cert_pem.as_bytes()).unwrap();
    fs::write(&key_path, key_pem.as_bytes()).unwrap();

    let mut config = test_config(McpWriteMode::ReadWrite);
    config.tls = Some(HttpTlsConfig {
        cert_path,
        key_path,
    });
    let handle = HttpServerHandle::start(vault.note.clone(), config).unwrap();
    let addr = handle.local_addr();

    // `ring` is the provider enabled for both axum-server and this test client.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let root = ureq::tls::Certificate::from_pem(cert_pem.as_bytes()).unwrap();
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(ureq::tls::RootCerts::new_with_certs(&[root]))
        .unversioned_rustls_crypto_provider(provider)
        .build();
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .tls_config(tls)
        .build()
        .new_agent();
    let client = TestClient::with_agent(agent, format!("https://{addr}"), TOKEN);

    let pong = client.rpc(1, "ping", json!({}));
    assert_eq!(pong.status, 200, "{}", pong.body);
    assert_eq!(pong.json()["result"], json!({}));

    let created = client.tool(
        2,
        "note_create",
        json!({ "title": "TLS note", "body": "written over https" }),
    );
    assert_eq!(created["isError"], false);
    let id = created["structuredContent"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let read = client.tool(3, "note_read", json!({ "id": id }));
    assert_eq!(read["isError"], false);
    assert_eq!(read["structuredContent"]["body"], "written over https");

    let unauthorized = client.post_with(
        "/mcp",
        Some("Bearer wrong-token"),
        Some("application/json"),
        &rpc_body(4, "ping", json!({})),
    );
    assert_eq!(unauthorized.status, 401);
    assert_eq!(unauthorized.header("www-authenticate"), Some("Bearer"));
    assert_sanitized_body(&unauthorized.body);

    // Plain HTTP against the TLS listener must fail.
    let plain = plain_agent();
    let plain_result = plain
        .post(&format!("http://{addr}/mcp"))
        .header("Authorization", &client.authorization)
        .header("Content-Type", "application/json")
        .send(&rpc_body(5, "ping", json!({})));
    assert!(
        plain_result.is_err(),
        "plain HTTP must not be served on a TLS listener"
    );

    handle.shutdown();
    assert_port_released(addr);
}

#[test]
fn shutdown_is_idempotent_and_releases_port() {
    let vault = TestVault::setup();
    let handle =
        HttpServerHandle::start(vault.note.clone(), test_config(McpWriteMode::ReadOnly)).unwrap();
    let addr = handle.local_addr();
    assert_ne!(addr.port(), 0);
    assert!(handle.is_running());
    let client = TestClient::new(addr, TOKEN);
    let pong = client.rpc(1, "ping", json!({}));
    assert_eq!(pong.status, 200);
    assert_eq!(pong.json()["result"], json!({}));

    let clone = handle.clone();
    handle.shutdown();
    assert!(!clone.is_running());
    assert_port_released(addr);

    // Shutting down another clone again is a no-op and returns promptly.
    let started = Instant::now();
    clone.shutdown();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_port_released(addr);

    // Dropping the last clone also stops the server and releases the port.
    let dropped =
        HttpServerHandle::start(vault.note.clone(), test_config(McpWriteMode::ReadOnly)).unwrap();
    let dropped_addr = dropped.local_addr();
    drop(dropped);
    assert_port_released(dropped_addr);
}

#[test]
fn http_and_core_share_the_same_vault_and_revision_state() {
    let vault = TestVault::setup();
    let handle =
        HttpServerHandle::start(vault.note.clone(), test_config(McpWriteMode::ReadWrite)).unwrap();
    let client = TestClient::new(handle.local_addr(), TOKEN);

    let created = client.tool(
        1,
        "note_create",
        json!({ "title": "Shared vault note", "body": "created over http" }),
    );
    assert_eq!(created["isError"], false);
    let id = created["structuredContent"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let rev0 = created["structuredContent"]["revision"]
        .as_str()
        .unwrap()
        .to_string();
    let path = created["structuredContent"]["path"]
        .as_str()
        .unwrap()
        .to_string();

    // Direct note-core read sees the note and file written through HTTP.
    let core_read = vault.note.read_by_id(&id).unwrap();
    assert_eq!(core_read.revision, rev0);
    assert_eq!(core_read.body, "created over http");
    assert!(vault.vault.join(&path).is_file());

    // A second NoteService (like another stdio/CLI process) shares the vault.
    let second = NoteService::open(
        &vault.vault,
        Some(vault.cache.clone()),
        Arc::new(SystemClock) as Arc<dyn Clock>,
    )
    .unwrap();
    let second_read = second.read_by_id(&id).unwrap();
    assert_eq!(second_read.revision, rev0);

    // Update through the existing stdio handler on the second service instance.
    let stdio_update = handle_message(
        &second,
        McpWriteMode::ReadWrite,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "note_update",
                "arguments": {
                    "id": id,
                    "expected_revision": rev0,
                    "append": "updated via stdio"
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    assert_eq!(stdio_update["result"]["isError"], false);
    let rev1 = stdio_update["result"]["structuredContent"]["revision"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(rev1, rev0);

    // HTTP immediately observes the stdio/core write and new revision.
    let http_read = client.tool(2, "note_read", json!({ "id": id }));
    assert_eq!(http_read["isError"], false);
    assert_eq!(http_read["structuredContent"]["revision"], rev1);
    let http_body = http_read["structuredContent"]["body"].as_str().unwrap();
    assert!(http_body.contains("created over http"));
    assert!(http_body.contains("updated via stdio"));
    let core_after = vault.note.read_by_id(&id).unwrap();
    assert_eq!(core_after.revision, rev1);
    assert!(core_after.body.contains("updated via stdio"));

    // A note created through stdio MCP is readable through HTTP.
    let stdio_create = handle_message(
        &second,
        McpWriteMode::ReadWrite,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "note_create",
                "arguments": { "title": "Created over stdio", "body": "from stdio handler" }
            }
        })
        .to_string(),
    )
    .unwrap();
    assert_eq!(stdio_create["result"]["isError"], false);
    let stdio_id = stdio_create["result"]["structuredContent"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let http_read_stdio = client.tool(3, "note_read", json!({ "id": stdio_id }));
    assert_eq!(http_read_stdio["isError"], false);
    assert_eq!(
        http_read_stdio["structuredContent"]["body"],
        "from stdio handler"
    );

    handle.shutdown();
}

#[test]
fn concurrent_http_updates_are_serialized_by_revision() {
    let vault = TestVault::setup();
    let handle =
        HttpServerHandle::start(vault.note.clone(), test_config(McpWriteMode::ReadWrite)).unwrap();
    let addr = handle.local_addr();
    let client = TestClient::new(addr, TOKEN);

    let created = client.tool(
        1,
        "note_create",
        json!({ "title": "Concurrent note", "body": "initial body" }),
    );
    assert_eq!(created["isError"], false);
    let id = created["structuredContent"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let rev0 = created["structuredContent"]["revision"]
        .as_str()
        .unwrap()
        .to_string();

    const WRITERS: usize = 6;
    let barrier = Arc::new(Barrier::new(WRITERS + 1));
    let mut joins = Vec::new();
    for index in 0..WRITERS {
        let id = id.clone();
        let rev0 = rev0.clone();
        let barrier = Arc::clone(&barrier);
        joins.push(thread::spawn(move || {
            let client = TestClient::new(addr, TOKEN);
            let body = format!("winner body {index}");
            let request = rpc_body(
                index as u64,
                "tools/call",
                json!({
                    "name": "note_update",
                    "arguments": {
                        "id": id,
                        "expected_revision": rev0,
                        "body": body
                    }
                }),
            );
            barrier.wait();
            let response = client.post("/mcp", &request);
            assert_eq!(
                response.status, 200,
                "concurrent HTTP update failed: {}",
                response.body
            );
            let value = response.json();
            assert_eq!(value["id"], index as u64);
            let result = value["result"].clone();
            assert!(result.is_object(), "missing tool result: {value}");
            (body, result)
        }));
    }
    barrier.wait();

    let outcomes: Vec<(String, Value)> = joins
        .into_iter()
        .map(|join| join.join().expect("writer thread panicked"))
        .collect();
    let successes: Vec<&(String, Value)> = outcomes
        .iter()
        .filter(|(_, result)| result["isError"] == false)
        .collect();
    assert_eq!(
        successes.len(),
        1,
        "exactly one concurrent writer must commit: {outcomes:?}"
    );
    let (winner_body, winner_result) = successes[0];
    let winner_revision = winner_result["structuredContent"]["revision"]
        .as_str()
        .unwrap()
        .to_string();

    let mut conflicts = 0;
    for (body, result) in &outcomes {
        if result["isError"] == true {
            conflicts += 1;
            assert_eq!(
                result["structuredContent"]["error"]["code"],
                "REVISION_CONFLICT"
            );
            assert_eq!(
                result["structuredContent"]["error"]["current_revision"],
                winner_revision
            );
            assert_ne!(body, winner_body);
        }
    }
    assert_eq!(conflicts, WRITERS - 1);

    let read = client.tool(99, "note_read", json!({ "id": id }));
    assert_eq!(read["isError"], false);
    assert_eq!(read["structuredContent"]["revision"], winner_revision);
    let final_body = read["structuredContent"]["body"].as_str().unwrap();
    assert_eq!(final_body, winner_body);
    for (body, _) in &outcomes {
        if body != winner_body {
            assert!(!final_body.contains(body));
        }
    }

    handle.shutdown();
}
