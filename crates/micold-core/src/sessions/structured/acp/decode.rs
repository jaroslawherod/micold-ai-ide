//! Decoding the agent's lines (ACP, agent to client).

use serde_json::Value;

/// A JSON-RPC error object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

impl RpcError {
    /// `-32002`: the session is unknown to the agent.
    pub fn is_session_not_found(&self) -> bool {
        self.code == super::SESSION_NOT_FOUND
    }

    /// `-32000`: the agent wants a sign-in.
    pub fn is_auth_required(&self) -> bool {
        self.code == super::AUTH_REQUIRED
    }
}

/// One line the agent wrote, typed. Never fails: a line that is not ACP is a variant too.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    /// The answer to a request this client sent (its numeric `id`).
    Response {
        id: u64,
        outcome: Result<Value, RpcError>,
    },
    /// A message with no `id`: `session/update`.
    Notification { method: String, params: Value },
    /// A request from the agent (`session/request_permission`): `id` as written, to echo back.
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    /// Not JSON.
    Unreadable(String),
    /// JSON that is not a JSON-RPC message this client understands.
    Unrecognised,
}

/// Type one line of the agent's stdout.
pub fn parse_incoming(line: &str) -> Incoming {
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return Incoming::Unreadable(line.to_string());
    };
    let Some(object) = value.as_object() else {
        return Incoming::Unrecognised;
    };
    let method = object.get("method").and_then(Value::as_str);
    let params = object.get("params").cloned().unwrap_or(Value::Null);
    match (method, object.get("id")) {
        (Some(method), None) => Incoming::Notification {
            method: method.to_string(),
            params,
        },
        (Some(method), Some(id)) => Incoming::Request {
            id: id.clone(),
            method: method.to_string(),
            params,
        },
        (None, Some(id)) => {
            let Some(id) = id.as_u64() else {
                return Incoming::Unrecognised;
            };
            if let Some(error) = object.get("error") {
                return Incoming::Response {
                    id,
                    outcome: Err(RpcError {
                        code: error["code"].as_i64().unwrap_or(0),
                        message: error["message"].as_str().unwrap_or_default().to_string(),
                    }),
                };
            }
            match object.get("result") {
                Some(result) => Incoming::Response {
                    id,
                    outcome: Ok(result.clone()),
                },
                None => Incoming::Unrecognised,
            }
        }
        (None, None) => Incoming::Unrecognised,
    }
}

/// What the agent's `initialize` result advertises that this client uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AgentCapabilities {
    /// `agentCapabilities.loadSession`.
    pub load_session: bool,
    /// `agentCapabilities.mcpCapabilities.http`.
    pub mcp_http: bool,
    /// `agentCapabilities.mcpCapabilities.sse`.
    pub mcp_sse: bool,
}

/// The capabilities of an `initialize` result; every absent flag is `false`.
pub fn agent_capabilities(result: &Value) -> AgentCapabilities {
    let caps = &result["agentCapabilities"];
    AgentCapabilities {
        load_session: caps["loadSession"].as_bool().unwrap_or(false),
        mcp_http: caps["mcpCapabilities"]["http"].as_bool().unwrap_or(false),
        mcp_sse: caps["mcpCapabilities"]["sse"].as_bool().unwrap_or(false),
    }
}

/// What a `session/new` (or `session/load`) result advertises the client may change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdvertisedControls {
    /// `modes.availableModes[].id`.
    pub modes: Vec<String>,
    /// The `configOptions` entry of category `mode`: its id and the values it takes.
    pub mode_option: Option<(String, Vec<String>)>,
    /// `models.availableModels[].modelId` (unstable in ACP).
    pub models: Vec<String>,
}

/// The setters a `session/new` result advertises; everything absent stays empty.
pub fn advertised_controls(result: &Value) -> AdvertisedControls {
    let ids = |list: &Value, key: &str| -> Vec<String> {
        list.as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| item[key].as_str().map(str::to_string))
            .collect()
    };
    let mode_option = result["configOptions"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|option| option["category"].as_str() == Some("mode"))
        .and_then(|option| {
            Some((
                option["id"].as_str()?.to_string(),
                ids(&option["options"], "value"),
            ))
        });
    AdvertisedControls {
        modes: ids(&result["modes"]["availableModes"], "id"),
        mode_option,
        models: ids(&result["models"]["availableModels"], "modelId"),
    }
}

/// The `sessionId` of a `session/new` result.
pub fn session_id_of(result: &Value) -> Option<String> {
    result["sessionId"].as_str().map(str::to_string)
}

/// A tool call's `status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
}

/// A `session/update`, typed.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// `agent_message_chunk`: more answer text.
    Text(String),
    /// `agent_thought_chunk`: more reasoning text.
    Thought(String),
    /// `user_message_chunk`: the user's message, replayed by `session/load`.
    UserText(String),
    /// `tool_call`; `input` is `rawInput` as JSON text.
    ToolCall {
        id: String,
        title: String,
        kind: Option<String>,
        input: String,
    },
    /// `tool_call_update`; `content` is the text blocks, joined.
    ToolUpdate {
        id: String,
        status: ToolStatus,
        content: String,
    },
    /// `usage_update`: tokens in the context.
    Usage { used: u64 },
    /// Any other variant (`plan`, `available_commands_update`, `current_mode_update`, new ones),
    /// by name; tolerated, never dropped.
    Other(String),
}

/// The update of a `session/update`'s params, or `None` when it carries none.
pub fn parse_update(params: &Value) -> Option<Update> {
    let update = params.get("update")?;
    let kind = update["sessionUpdate"].as_str()?;
    let text = || {
        update["content"]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    Some(match kind {
        "agent_message_chunk" => Update::Text(text()),
        "agent_thought_chunk" => Update::Thought(text()),
        "user_message_chunk" => Update::UserText(text()),
        "tool_call" => Update::ToolCall {
            id: update["toolCallId"].as_str()?.to_string(),
            title: update["title"].as_str().unwrap_or_default().to_string(),
            kind: update["kind"].as_str().map(str::to_string),
            input: update
                .get("rawInput")
                .map(Value::to_string)
                .unwrap_or_default(),
        },
        "tool_call_update" => Update::ToolUpdate {
            id: update["toolCallId"].as_str()?.to_string(),
            status: match update["status"].as_str() {
                Some("failed") => ToolStatus::Failed,
                Some("completed") => ToolStatus::Completed,
                Some("in_progress") => ToolStatus::InProgress,
                _ => ToolStatus::Pending,
            },
            content: tool_text(&update["content"]),
        },
        "usage_update" => Update::Usage {
            used: update["used"].as_u64()?,
        },
        other => Update::Other(other.to_string()),
    })
}

/// The text of a tool update's content blocks (`{"type":"content","content":{"type":"text"}}`).
fn tool_text(content: &Value) -> String {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| block["content"]["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// One option of a permission request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionOption {
    pub id: String,
    pub name: String,
    /// `allow_once`, `allow_always`, `reject_once`, `reject_always`.
    pub kind: String,
}

/// A `session/request_permission`.
#[derive(Debug, Clone, PartialEq)]
pub struct PermissionRequest {
    pub tool_call_id: String,
    /// The tool call's `title`, else its `kind`.
    pub title: String,
    pub input: String,
    pub options: Vec<PermissionOption>,
}

/// The permission request in a `session/request_permission`'s params.
pub fn parse_permission_request(params: &Value) -> Option<PermissionRequest> {
    let call = params.get("toolCall")?;
    let title = call["title"]
        .as_str()
        .or(call["kind"].as_str())?
        .to_string();
    let options = params["options"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|option| {
            Some(PermissionOption {
                id: option["optionId"].as_str()?.to_string(),
                name: option["name"].as_str().unwrap_or_default().to_string(),
                kind: option["kind"].as_str().unwrap_or_default().to_string(),
            })
        })
        .collect();
    Some(PermissionRequest {
        tool_call_id: call["toolCallId"].as_str().unwrap_or_default().to_string(),
        title,
        input: call
            .get("rawInput")
            .map(Value::to_string)
            .unwrap_or_default(),
        options,
    })
}

/// How a `session/prompt` response's `stopReason` ends the turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopOutcome {
    /// The `Result` subtype: `success`, `cancelled`, or the reason itself.
    pub subtype: String,
    pub is_error: bool,
    /// A note for the reasons that are not a plain end or a cancel.
    pub notice: Option<String>,
}

/// The turn end for `reason`.
pub fn stop_outcome(reason: &str) -> StopOutcome {
    let (subtype, is_error, notice) = match reason {
        "end_turn" => ("success", false, None),
        // An error result, as Claude's interrupted turn is: the transcript shows it as interrupted
        // when Stop was asked (M1c L2).
        "cancelled" => ("cancelled", true, None),
        "refusal" | "max_tokens" | "max_turn_requests" => (
            reason,
            true,
            Some(format!("The agent ended the turn: {reason}")),
        ),
        other => (
            other,
            false,
            Some(format!(
                "The agent ended the turn with an unknown reason: {other}"
            )),
        ),
    };
    StopOutcome {
        subtype: subtype.to_string(),
        is_error,
        notice,
    }
}
