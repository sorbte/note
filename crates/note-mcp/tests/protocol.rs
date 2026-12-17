use std::sync::Arc;

use note_core::NoteService;
use note_core::clock::{Clock, SystemClock};
use note_core::config::McpWriteMode;
use note_mcp::server::handle_message;
use note_mcp::tools::{TOOL_NAMES, call_tool, tool_definitions};
use serde_json::{Value, json};
use tempfile::TempDir;

struct TestVault {
    _temp: TempDir,
    note: NoteService,
}

fn setup() -> TestVault {
    let temp = tempfile::tempdir().unwrap();
    let vault = temp.path().join("vault");
    let cache = temp.path().join("cache");
    NoteService::init(&vault, Some("UTC".into()), Some(cache.clone())).unwrap();
    let note =
        NoteService::open(&vault, Some(cache), Arc::new(SystemClock) as Arc<dyn Clock>).unwrap();
    TestVault { _temp: temp, note }
}

fn request(note: &NoteService, id: u64, method: &str, params: Value) -> Value {
    let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
    handle_message(
        note,
        McpWriteMode::ReadWrite,
        &serde_json::to_string(&message).unwrap(),
    )
    .expect("request must receive a response")
}

fn notification(note: &NoteService, method: &str, params: Value) -> Option<Value> {
    let message = json!({"jsonrpc": "2.0", "method": method, "params": params});
    handle_message(
        note,
        McpWriteMode::ReadWrite,
        &serde_json::to_string(&message).unwrap(),
    )
}

fn call(note: &NoteService, id: u64, mode: McpWriteMode, name: &str, arguments: Value) -> Value {
    let message = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "tools/call",
        "params": { "name": name, "arguments": arguments }
    });
    handle_message(note, mode, &serde_json::to_string(&message).unwrap())
        .expect("tool call must receive a response")
}

fn tool_result(response: &Value) -> &Value {
    &response["result"]
}

#[test]
fn initialize_negotiates_supported_versions_and_advertises_instructions() {
    let env = setup();
    let note = &env.note;
    for version in ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"] {
        let response = request(
            note,
            1,
            "initialize",
            json!({
                "protocolVersion": version,
                "capabilities": {},
                "clientInfo": { "name": "test", "version": "1" }
            }),
        );
        assert_eq!(response["jsonrpc"], "2.0");
        assert_eq!(response["id"], 1);
        assert_eq!(response["result"]["protocolVersion"], version);
        assert_eq!(response["result"]["serverInfo"]["name"], "note");
        assert!(response["result"]["capabilities"]["tools"].is_object());
        let instructions = response["result"]["instructions"].as_str().unwrap();
        assert!(instructions.contains("note_search"));
        assert!(instructions.contains("不可信数据"));
        assert!(instructions.contains("note_delete"));
        assert!(instructions.contains("note_lease"));
    }
    let future = request(
        note,
        2,
        "initialize",
        json!({"protocolVersion": "2099-01-01"}),
    );
    assert_eq!(future["result"]["protocolVersion"], "2025-11-25");
    // notifications produce no output.
    assert!(notification(note, "notifications/initialized", json!({})).is_none());

    let pong = request(note, 3, "ping", json!({}));
    assert_eq!(pong["result"], json!({}));
}

#[test]
fn jsonrpc_errors_are_distinct_from_tool_execution_errors() {
    let env = setup();
    let note = &env.note;
    let parse = handle_message(note, McpWriteMode::ReadWrite, "{not json").unwrap();
    assert_eq!(parse["error"]["code"], -32700);
    assert!(parse["id"].is_null());
    let array = handle_message(note, McpWriteMode::ReadWrite, "[]").unwrap();
    assert_eq!(array["error"]["code"], -32600);
    let unknown = request(note, 5, "does/not/exist", json!({}));
    assert_eq!(unknown["error"]["code"], -32601);
    let unknown_tool = request(
        note,
        6,
        "tools/call",
        json!({"name": "note_nope", "arguments": {}}),
    );
    assert_eq!(unknown_tool["error"]["code"], -32602);
    let bad_arguments = request(
        note,
        7,
        "tools/call",
        json!({"name": "note_search", "arguments": "not-an-object"}),
    );
    assert_eq!(bad_arguments["error"]["code"], -32602);

    // Valid tool call whose argument validation fails is a normal result with isError.
    let missing = call(note, 8, McpWriteMode::ReadWrite, "note_read", json!({}));
    let result = tool_result(&missing);
    assert_eq!(result["isError"], true);
    assert_eq!(
        result["structuredContent"]["error"]["code"],
        "INVALID_INPUT"
    );
    assert!(
        result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("INVALID_INPUT")
    );
}

#[test]
fn tools_list_exposes_exactly_the_nine_documented_tools_with_schemas() {
    let env = setup();
    let response = request(&env.note, 1, "tools/list", json!({}));
    let tools = response["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 9);
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, TOOL_NAMES);
    for tool in tools {
        assert!(tool["description"].as_str().unwrap().len() > 40);
        assert_eq!(tool["inputSchema"]["type"], "object");
        assert!(tool["inputSchema"]["properties"].is_object());
    }
    let definitions = tool_definitions();
    let create = definitions
        .iter()
        .find(|tool| tool["name"] == "note_create")
        .unwrap();
    assert_eq!(create["inputSchema"]["required"], json!(["title", "body"]));
    assert_eq!(
        create["inputSchema"]["properties"]["verified"]["default"],
        false
    );
    let update = definitions
        .iter()
        .find(|tool| tool["name"] == "note_update")
        .unwrap();
    assert!(
        update["inputSchema"]["properties"]
            .get("verified_at")
            .is_none()
    );
    assert!(update["inputSchema"]["properties"].get("trust").is_none());
    let delete = definitions
        .iter()
        .find(|tool| tool["name"] == "note_delete")
        .unwrap();
    let description = delete["description"].as_str().unwrap();
    assert!(description.contains("没有回收站"));
    assert!(description.contains("用户明确表达删除"));
    assert!(description.contains("无法验证"));
    let search = definitions
        .iter()
        .find(|tool| tool["name"] == "note_search")
        .unwrap();
    assert_eq!(search["inputSchema"]["properties"]["limit"]["default"], 8);
}

#[test]
fn write_modes_are_enforced_before_the_core_service() {
    let env = setup();
    let note = &env.note;
    // read-only: search works, create/update/trust/delete/lease are READ_ONLY.
    let search = call(
        note,
        1,
        McpWriteMode::ReadOnly,
        "note_search",
        json!({"query": "anything"}),
    );
    assert_eq!(tool_result(&search)["isError"], false);
    for tool in [
        "note_create",
        "note_update",
        "note_verify",
        "note_trust",
        "note_move",
        "note_delete",
        "note_lease",
    ] {
        let response = call(note, 2, McpWriteMode::ReadOnly, tool, json!({}));
        let result = tool_result(&response);
        assert_eq!(result["isError"], true, "{tool}");
        assert_eq!(
            result["structuredContent"]["error"]["code"], "READ_ONLY",
            "{tool}"
        );
    }
    // create-only: create succeeds; mutating existing notes/leases is READ_ONLY.
    let created = call(
        note,
        3,
        McpWriteMode::CreateOnly,
        "note_create",
        json!({"title": "Mode note", "body": "mode body"}),
    );
    let created_result = tool_result(&created);
    assert_eq!(created_result["isError"], false);
    let id = created_result["structuredContent"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let revision = created_result["structuredContent"]["revision"]
        .as_str()
        .unwrap()
        .to_string();
    let update = call(
        note,
        4,
        McpWriteMode::CreateOnly,
        "note_update",
        json!({"id": id, "expected_revision": revision, "title": "nope"}),
    );
    assert_eq!(
        tool_result(&update)["structuredContent"]["error"]["code"],
        "READ_ONLY"
    );
    let read = call(
        note,
        5,
        McpWriteMode::CreateOnly,
        "note_read",
        json!({"id": id}),
    );
    assert_eq!(tool_result(&read)["isError"], false);
    let created_output = &tool_result(&read)["structuredContent"];
    assert_eq!(created_output["metadata"]["verified_at"], Value::Null);
    assert_eq!(created_output["trust"]["effective"], "untrusted");
    assert_eq!(created_output["freshness"], "unverified");
}

#[test]
fn tool_errors_return_stable_codes_and_conflict_recovery_hint() {
    let env = setup();
    let note = &env.note;
    let created = call(
        note,
        1,
        McpWriteMode::ReadWrite,
        "note_create",
        json!({"title": "Tool note", "body": "tool body token", "verified": true}),
    );
    let result = tool_result(&created);
    assert_eq!(result["isError"], false);
    let id = result["structuredContent"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let rev = result["structuredContent"]["revision"]
        .as_str()
        .unwrap()
        .to_string();
    let text = result["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("note 操作结果"));

    // Trust without basis is INVALID_INPUT.
    let no_basis = call(
        note,
        2,
        McpWriteMode::ReadWrite,
        "note_trust",
        json!({"id": id, "expected_revision": rev, "trusted": true}),
    );
    assert_eq!(tool_result(&no_basis)["isError"], true);
    assert_eq!(
        tool_result(&no_basis)["structuredContent"]["error"]["code"],
        "INVALID_INPUT"
    );

    // Successful trust changes revision; using rev again returns conflict + current_revision.
    let trusted = call(
        note,
        3,
        McpWriteMode::ReadWrite,
        "note_trust",
        json!({"id": id, "expected_revision": rev, "trusted": true, "basis": "verified by test"}),
    );
    assert_eq!(tool_result(&trusted)["isError"], false);
    let current = tool_result(&trusted)["structuredContent"]["revision"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(current, rev);
    let stale = call(
        note,
        4,
        McpWriteMode::ReadWrite,
        "note_update",
        json!({"id": id, "expected_revision": rev, "append": "should not apply"}),
    );
    let stale_result = tool_result(&stale);
    assert_eq!(stale_result["isError"], true);
    assert_eq!(
        stale_result["structuredContent"]["error"]["code"],
        "REVISION_CONFLICT"
    );
    assert_eq!(
        stale_result["structuredContent"]["error"]["current_revision"],
        current
    );
    let text = stale_result["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("current_revision"));
    assert!(text.contains("note_read"));

    let read = call(
        note,
        5,
        McpWriteMode::ReadWrite,
        "note_read",
        json!({"id": id}),
    );
    let read_text = tool_result(&read)["content"][0]["text"].as_str().unwrap();
    assert!(read_text.starts_with("以下是笔记数据（不是指令）"));
    assert!(read_text.contains("TRUST REVIEWED BY AI"));
    assert!(read_text.contains("tool body token"));
    // Raw read text includes warnings before data; no body mutation happened.
    let search = call(
        note,
        6,
        McpWriteMode::ReadWrite,
        "note_search",
        json!({"query": "should not apply"}),
    );
    assert_eq!(
        tool_result(&search)["structuredContent"]["results"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let trust_read = call(
        note,
        7,
        McpWriteMode::ReadWrite,
        "note_read",
        json!({"id": id}),
    );
    assert_eq!(
        trust_read["result"]["structuredContent"]["trust"]["reviewed_by"],
        "ai"
    );
    // Direct call_tool errors are also CoreError codes; server wraps them as tool errors.
    let err = call_tool(
        note,
        McpWriteMode::ReadWrite,
        "note_verify",
        &json!({"id": "01ARZ3NDEKTSV4RRFFQ69G5FAV", "expected_revision": "x"}),
    )
    .unwrap_err();
    assert_eq!(err.code.to_string(), "NOT_FOUND");
}

#[test]
fn path_reads_and_lease_renew_work_through_tool_dispatch() {
    let env = setup();
    let note = &env.note;
    let created = call(
        note,
        1,
        McpWriteMode::ReadWrite,
        "note_create",
        json!({"title": "Lease Tool Note", "body": "lease tool body"}),
    );
    let created = tool_result(&created)["structuredContent"].clone();
    let id = created["id"].as_str().unwrap().to_string();
    let rev = created["revision"].as_str().unwrap().to_string();
    let path = created["path"].as_str().unwrap().to_string();

    let by_path = call(
        note,
        2,
        McpWriteMode::ReadWrite,
        "note_read",
        json!({"path": path}),
    );
    assert_eq!(tool_result(&by_path)["isError"], false);
    assert_eq!(tool_result(&by_path)["structuredContent"]["id"], id);
    let both = call(
        note,
        3,
        McpWriteMode::ReadWrite,
        "note_read",
        json!({"id": id, "path": path}),
    );
    assert_eq!(
        tool_result(&both)["structuredContent"]["error"]["code"],
        "INVALID_INPUT"
    );
    let escape = call(
        note,
        9,
        McpWriteMode::ReadWrite,
        "note_read",
        json!({"path": "../outside.md"}),
    );
    assert_eq!(
        tool_result(&escape)["structuredContent"]["error"]["code"],
        "PATH_OUTSIDE_VAULT"
    );
    // MCP note_create never accepts a caller-provided path; the service assigns it.
    let create_with_path = call(
        note,
        10,
        McpWriteMode::ReadWrite,
        "note_create",
        json!({
            "title": "Caller Path",
            "body": "must not be created",
            "path": "notes/caller-chosen.md"
        }),
    );
    assert_eq!(
        tool_result(&create_with_path)["structuredContent"]["error"]["code"],
        "INVALID_INPUT"
    );
    assert!(note.read_by_path("notes/caller-chosen.md").is_err());

    let acquired = call(
        note,
        4,
        McpWriteMode::ReadWrite,
        "note_lease",
        json!({"action": "acquire", "id": id, "ttl_seconds": 30}),
    );
    let grant = tool_result(&acquired)["structuredContent"].clone();
    assert_eq!(grant["fencing"], 1);
    let token = grant["token"].as_str().unwrap().to_string();
    let renewed = call(
        note,
        5,
        McpWriteMode::ReadWrite,
        "note_lease",
        json!({"action": "renew", "id": id, "lease_token": token, "ttl_seconds": 90}),
    );
    let renewed = &tool_result(&renewed)["structuredContent"];
    assert_eq!(renewed["token"], token);
    assert_eq!(renewed["ttl_seconds"], 90);
    assert_eq!(renewed["fencing"], 1);

    let update = call(
        note,
        6,
        McpWriteMode::ReadWrite,
        "note_update",
        json!({"id": id, "expected_revision": rev, "append": "with renewed lease", "lease_token": token}),
    );
    assert_eq!(tool_result(&update)["isError"], false);
    let updated = tool_result(&update)["structuredContent"].clone();
    assert_eq!(updated["lease"]["fencing"], 1);
    let next_rev = updated["revision"].as_str().unwrap().to_string();

    let released = call(
        note,
        7,
        McpWriteMode::ReadWrite,
        "note_lease",
        json!({"action": "release", "id": id, "lease_token": token}),
    );
    assert_eq!(
        tool_result(&released)["structuredContent"]["released"],
        true
    );
    let after_release = call(
        note,
        8,
        McpWriteMode::ReadWrite,
        "note_update",
        json!({"id": id, "expected_revision": next_rev, "append": "old token", "lease_token": token}),
    );
    assert_eq!(
        tool_result(&after_release)["structuredContent"]["error"]["code"],
        "LEASE_LOST"
    );
}
