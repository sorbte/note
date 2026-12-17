use std::io::{BufRead, Write};

use note_core::NoteService;
use note_core::config::McpWriteMode;
use serde_json::{Value, json};

use crate::protocol::{initialize_result, rpc_error, rpc_result, tool_error};
use crate::tools::{call_tool, is_known_tool, tool_definitions};

/// Handle one line-delimited JSON-RPC message. Returns `None` for
/// notifications (messages without an `id`).
pub fn handle_message(note: &NoteService, mode: McpWriteMode, line: &str) -> Option<Value> {
    let message: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(_) => {
            return Some(rpc_error(
                Value::Null,
                -32700,
                "Parse error: message is not valid JSON",
                None,
            ));
        }
    };
    let Some(object) = message.as_object() else {
        return Some(rpc_error(
            Value::Null,
            -32600,
            "Invalid Request: expected a JSON object",
            None,
        ));
    };
    let id = object.get("id").cloned();
    let id_for_error = id.clone().unwrap_or(Value::Null);
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return id.as_ref().map(|_| {
            rpc_error(
                id_for_error,
                -32600,
                "Invalid Request: jsonrpc must be \"2.0\"",
                None,
            )
        });
    }
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        return id.as_ref().map(|_| {
            rpc_error(
                id_for_error,
                -32600,
                "Invalid Request: method must be a string",
                None,
            )
        });
    };
    let params = object.get("params").cloned().unwrap_or_else(|| json!({}));
    let result = match method {
        "initialize" => {
            let requested = params.get("protocolVersion").and_then(Value::as_str);
            Some(Ok(initialize_result(requested)))
        }
        "ping" => Some(Ok(json!({}))),
        "tools/list" => Some(Ok(json!({ "tools": tool_definitions() }))),
        "tools/call" => Some(handle_tool_call(note, mode, &params)),
        m if m.starts_with("notifications/") => {
            if id.is_some() {
                Some(Ok(json!({})))
            } else {
                None
            }
        }
        _ => Some(Err((-32601, format!("Method not found: {method}")))),
    };
    let result = result?;
    let id = id?;
    Some(match result {
        Ok(result) => rpc_result(id, result),
        Err((code, message)) => rpc_error(id, code, message, None),
    })
}

fn handle_tool_call(
    note: &NoteService,
    mode: McpWriteMode,
    params: &Value,
) -> Result<Value, (i64, String)> {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return Err((
            -32602,
            "Invalid params: tools/call requires a tool name".to_string(),
        ));
    };
    if !is_known_tool(name) {
        return Err((-32602, format!("Invalid params: unknown tool `{name}`")));
    }
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    if !arguments.is_object() && !arguments.is_null() {
        return Err((
            -32602,
            "Invalid params: tool arguments must be a JSON object".to_string(),
        ));
    }
    match call_tool(note, mode, name, &arguments) {
        Ok(call_result) => Ok(call_result),
        Err(error) => Ok(tool_error(&error)),
    }
}

/// Serve newline-delimited JSON-RPC on `input`/`output` until EOF.
///
/// Stdout (`output`) receives only JSON-RPC responses; callers must send logs
/// to stderr. Notifications produce no output.
pub fn serve_stdio<R: BufRead, W: Write>(
    note: &NoteService,
    mode: McpWriteMode,
    mut input: R,
    mut output: W,
) -> std::io::Result<()> {
    let mut line = String::new();
    loop {
        line.clear();
        let bytes = input.read_line(&mut line)?;
        if bytes == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(response) = handle_message(note, mode, trimmed) {
            let encoded = serde_json::to_string(&response).map_err(|err| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("failed to encode response: {err}"),
                )
            })?;
            output.write_all(encoded.as_bytes())?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}
