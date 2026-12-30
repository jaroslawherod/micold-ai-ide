//! Encoding the client's requests (ACP, client to agent): one JSON-RPC line each, ending in `\n`.

use serde_json::{json, Value};

fn line(value: Value) -> String {
    format!("{value}\n")
}

fn request(id: u64, method: &str, params: Value) -> String {
    line(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
}

/// `initialize`: protocol version 1 and no client capabilities (no `fs`, no `terminal`: the agent
/// uses its own tools).
pub fn encode_initialize(id: u64) -> String {
    request(
        id,
        "initialize",
        json!({"protocolVersion": 1, "clientCapabilities": {}}),
    )
}

/// `session/new` for `cwd` with no MCP servers.
pub fn encode_new_session(id: u64, cwd: &str) -> String {
    request(id, "session/new", json!({"cwd": cwd, "mcpServers": []}))
}

/// `session/load` of `session_id`.
pub fn encode_load_session(id: u64, session_id: &str, cwd: &str) -> String {
    request(
        id,
        "session/load",
        json!({"sessionId": session_id, "cwd": cwd, "mcpServers": []}),
    )
}

/// The zero-width space that keeps an agent from running a prompt starting `/` as a slash command.
const ZERO_WIDTH_SPACE: char = '\u{200b}';

/// `session/prompt` with `text` as one text block; `escape_slash` puts a zero-width space before a
/// leading `/`.
pub fn encode_prompt(id: u64, session_id: &str, text: &str, escape_slash: bool) -> String {
    let text = if escape_slash && text.starts_with('/') {
        format!("{ZERO_WIDTH_SPACE}{text}")
    } else {
        text.to_string()
    };
    request(
        id,
        "session/prompt",
        json!({"sessionId": session_id, "prompt": [{"type": "text", "text": text}]}),
    )
}

/// `session/cancel`, a notification: the turn ends with `stopReason: cancelled`.
pub fn encode_cancel(session_id: &str) -> String {
    line(json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": session_id}}))
}

/// The reply to the agent's request `id` that cancels it (a permission request nobody answers).
pub fn encode_permission_cancelled(id: &Value) -> String {
    line(json!({"jsonrpc": "2.0", "id": id, "result": {"outcome": {"outcome": "cancelled"}}}))
}

/// The reply to an agent request this client does not serve (`-32601`).
pub fn encode_error_reply(id: &Value, method: &str) -> String {
    line(json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": -32601, "message": format!("Method not found: {method}")}
    }))
}

/// `session/set_mode`: switch the agent to its advertised mode `mode_id`.
pub fn encode_set_mode(id: u64, session_id: &str, mode_id: &str) -> String {
    request(
        id,
        "session/set_mode",
        json!({"sessionId": session_id, "modeId": mode_id}),
    )
}

/// `session/set_config_option`: set the advertised option `config_id` to `value`.
pub fn encode_set_config_option(id: u64, session_id: &str, config_id: &str, value: &str) -> String {
    request(
        id,
        "session/set_config_option",
        json!({"sessionId": session_id, "configId": config_id, "value": value}),
    )
}

/// `session/set_model` (unstable in ACP: a dialect fallback for agents that advertise models but no
/// config option for them).
pub fn encode_set_model(id: u64, session_id: &str, model_id: &str) -> String {
    request(
        id,
        "session/set_model",
        json!({"sessionId": session_id, "modelId": model_id}),
    )
}

/// The reply to the agent's permission request `id` that picks its option `option_id`.
pub fn encode_permission_selected(id: &Value, option_id: &str) -> String {
    line(json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {"outcome": {"outcome": "selected", "optionId": option_id}}
    }))
}
