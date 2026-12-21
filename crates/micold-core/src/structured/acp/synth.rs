//! ACP updates as stream-json lines.
//!
//! The event model keeps each CLI line in `raw`, and a saved history re-parses `raw` with
//! [`parse_line`](super::super::parse_line) (`saved.rs`). An ACP event therefore carries a
//! stream-json line of the same meaning, so it survives a save, a reload and the transcript
//! builder exactly as Claude's events do. Each function returns one line without its newline.

use serde_json::{json, Value};

fn message(kind: &str, content: Value) -> String {
    json!({"type": kind, "message": {"role": kind, "content": content}}).to_string()
}

/// A partial-message text (or thinking) delta.
pub fn delta_line(text: &str, thinking: bool) -> String {
    let delta = if thinking {
        json!({"type": "thinking_delta", "thinking": text})
    } else {
        json!({"type": "text_delta", "text": text})
    };
    json!({"type": "stream_event", "event": {"type": "content_block_delta", "index": 0, "delta": delta}})
        .to_string()
}

/// A whole assistant message of one text block, or of one thinking block.
pub fn assistant_line(text: &str, thinking: bool) -> String {
    let block = if thinking {
        json!({"type": "thinking", "thinking": text})
    } else {
        json!({"type": "text", "text": text})
    };
    message("assistant", json!([block]))
}

/// An assistant message of one tool call; `input` is JSON text (anything else is kept as a string).
pub fn tool_use_line(id: &str, name: &str, input: &str) -> String {
    let input = serde_json::from_str::<Value>(input).unwrap_or_else(|_| json!(input));
    message(
        "assistant",
        json!([{"type": "tool_use", "id": id, "name": name, "input": input}]),
    )
}

/// A user message of one tool result.
pub fn tool_result_line(id: &str, content: &str, is_error: bool) -> String {
    message(
        "user",
        json!([{"type": "tool_result", "tool_use_id": id, "content": content, "is_error": is_error}]),
    )
}

/// The `result` line that ends a turn; `used` is the context tokens the agent last reported.
pub fn result_line(subtype: &str, is_error: bool, used: Option<u64>, session_id: &str) -> String {
    let mut line = json!({
        "type": "result",
        "subtype": subtype,
        "is_error": is_error,
        "session_id": session_id,
    });
    if let Some(used) = used {
        line["usage"] = json!({"input_tokens": used});
    }
    line.to_string()
}
