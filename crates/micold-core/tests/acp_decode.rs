//! #2740 T009 — decode goldens for the generic ACP wire (`structured::acp`): one line of the
//! agent's stdout becomes a typed message, a `session/update` becomes an update, a stop reason
//! becomes a turn end.
//!
//! **Unverified until T001.** Every line below is hand-written from the ACP spec and
//! `specs/2740-antigravity-cli/contracts/agy-acp.md`, not recorded from a real agent (see
//! `tests/fixtures/acp/README.md`).

use micold_core::sessions::structured::acp::{
    agent_capabilities, encode_cancel, encode_initialize, encode_load_session, encode_new_session,
    encode_prompt, login_link, parse_incoming, parse_permission_request, parse_update,
    session_id_of, stop_outcome, Incoming, ToolStatus, Update,
};
use serde_json::{json, Value};

fn update(line: &str) -> Update {
    let Incoming::Notification { method, params } = parse_incoming(line) else {
        panic!("{line} is a notification");
    };
    assert_eq!(method, "session/update");
    parse_update(&params).expect("an update")
}

const CHUNK: &str = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Hello "}}}}"#;

#[test]
fn a_message_chunk_is_text_and_a_thought_chunk_is_a_thought() {
    assert_eq!(update(CHUNK), Update::Text("Hello ".into()));
    let thought = CHUNK.replace("agent_message_chunk", "agent_thought_chunk");
    assert_eq!(update(&thought), Update::Thought("Hello ".into()));
    let user = CHUNK.replace("agent_message_chunk", "user_message_chunk");
    assert_eq!(update(&user), Update::UserText("Hello ".into()));
}

#[test]
fn a_tool_call_and_its_update_carry_id_title_kind_status_input_and_content() {
    let call = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call","toolCallId":"call-1","title":"Read file","kind":"read","status":"pending","rawInput":{"path":"a.txt"}}}}"#;
    let Update::ToolCall {
        id,
        title,
        kind,
        input,
    } = update(call)
    else {
        panic!("a tool call");
    };
    assert_eq!((id.as_str(), title.as_str()), ("call-1", "Read file"));
    assert_eq!(kind.as_deref(), Some("read"));
    assert_eq!(
        serde_json::from_str::<Value>(&input).unwrap(),
        json!({"path":"a.txt"})
    );

    let done = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call_update","toolCallId":"call-1","status":"completed","content":[{"type":"content","content":{"type":"text","text":"file body"}}]}}}"#;
    assert_eq!(
        update(done),
        Update::ToolUpdate {
            id: "call-1".into(),
            status: ToolStatus::Completed,
            content: "file body".into()
        }
    );
    let failed = done.replace("completed", "failed");
    assert!(matches!(
        update(&failed),
        Update::ToolUpdate {
            status: ToolStatus::Failed,
            ..
        }
    ));
    let running = done.replace("completed", "in_progress");
    assert!(matches!(
        update(&running),
        Update::ToolUpdate {
            status: ToolStatus::InProgress,
            ..
        }
    ));
}

#[test]
fn usage_is_read_and_an_unknown_variant_is_kept_by_name() {
    let usage = CHUNK.replace(
        r#""sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Hello "}"#,
        r#""sessionUpdate":"usage_update","used":1200,"size":200000"#,
    );
    assert_eq!(update(&usage), Update::Usage { used: 1200 });
    let plan = CHUNK.replace("agent_message_chunk", "plan");
    assert_eq!(update(&plan), Update::Other("plan".into()));
    let odd = CHUNK.replace("agent_message_chunk", "something_new");
    assert_eq!(update(&odd), Update::Other("something_new".into()));
}

#[test]
fn a_response_is_a_result_or_a_json_rpc_error_with_its_code() {
    match parse_incoming(r#"{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}"#) {
        Incoming::Response { id, outcome } => {
            assert_eq!(id, 3);
            assert_eq!(outcome.unwrap()["stopReason"], "end_turn");
        }
        other => panic!("{other:?}"),
    }
    let missing =
        r#"{"jsonrpc":"2.0","id":4,"error":{"code":-32002,"message":"Session not found: x"}}"#;
    let Incoming::Response { outcome, .. } = parse_incoming(missing) else {
        panic!("a response");
    };
    let err = outcome.unwrap_err();
    assert!(err.is_session_not_found());
    assert!(!err.is_auth_required());
    assert_eq!(err.message, "Session not found: x");
    let signed_out =
        r#"{"jsonrpc":"2.0","id":5,"error":{"code":-32000,"message":"Authentication required"}}"#;
    let Incoming::Response { outcome, .. } = parse_incoming(signed_out) else {
        panic!("a response");
    };
    assert!(outcome.unwrap_err().is_auth_required());
}

#[test]
fn an_agent_request_keeps_its_id_as_written() {
    let line = r#"{"jsonrpc":"2.0","id":900,"method":"session/request_permission","params":{"sessionId":"s1","toolCall":{"toolCallId":"call-p","title":"Run ls","kind":"execute","rawInput":{"command":"ls"}},"options":[{"optionId":"allow-once","name":"Allow","kind":"allow_once"},{"optionId":"reject-once","name":"Deny","kind":"reject_once"}]}}"#;
    let Incoming::Request { id, method, params } = parse_incoming(line) else {
        panic!("a request");
    };
    assert_eq!(id, json!(900));
    assert_eq!(method, "session/request_permission");
    let request = parse_permission_request(&params).expect("a permission request");
    assert_eq!(request.tool_call_id, "call-p");
    assert_eq!(request.title, "Run ls");
    assert_eq!(request.options.len(), 2);
    assert_eq!(request.options[0].kind, "allow_once");
}

#[test]
fn a_malformed_line_and_a_foreign_json_value_never_fail() {
    assert!(matches!(
        parse_incoming("not json"),
        Incoming::Unreadable(text) if text == "not json"
    ));
    assert!(matches!(
        parse_incoming(r#"{"hello":1}"#),
        Incoming::Unrecognised
    ));
    assert!(matches!(parse_incoming("[1,2]"), Incoming::Unrecognised));
    assert!(parse_update(&json!({"sessionId":"s1"})).is_none());
}

#[test]
fn the_initialize_result_reports_load_session_and_mcp_capabilities() {
    let full = json!({"protocolVersion":1,"agentCapabilities":{"loadSession":true,"mcpCapabilities":{"http":true,"sse":false}}});
    let caps = agent_capabilities(&full);
    assert!(caps.load_session && caps.mcp_http && !caps.mcp_sse);
    let bare = agent_capabilities(&json!({"protocolVersion":1}));
    assert!(!bare.load_session && !bare.mcp_http && !bare.mcp_sse);
    assert_eq!(
        session_id_of(&json!({"sessionId":"abc"})).as_deref(),
        Some("abc")
    );
    assert_eq!(session_id_of(&json!({})), None);
}

#[test]
fn a_stop_reason_ends_the_turn_and_only_an_unusual_one_adds_a_notice() {
    let end = stop_outcome("end_turn");
    assert!(!end.is_error);
    assert_eq!(end.subtype, "success");
    assert_eq!(end.notice, None);
    let cancelled = stop_outcome("cancelled");
    // An error result, as Claude's interrupted turn is, so the transcript shows it interrupted.
    assert!(cancelled.is_error);
    assert_eq!(cancelled.subtype, "cancelled");
    for reason in ["refusal", "max_tokens", "max_turn_requests"] {
        let outcome = stop_outcome(reason);
        assert!(outcome.is_error, "{reason}");
        assert!(outcome.notice.unwrap().contains(reason));
    }
    let unknown = stop_outcome("brand_new");
    assert!(unknown.notice.unwrap().contains("brand_new"));
}

fn value(line: &str) -> Value {
    assert!(
        line.ends_with('\n') && line.matches('\n').count() == 1,
        "{line:?}"
    );
    serde_json::from_str(line).unwrap()
}

#[test]
fn the_requests_are_one_json_rpc_line_each() {
    let init = value(&encode_initialize(1));
    assert_eq!(init["method"], "initialize");
    assert_eq!(init["id"], 1);
    assert!(init["params"]["clientCapabilities"].get("fs").is_none());
    let new = value(&encode_new_session(2, "/work"));
    assert_eq!(new["method"], "session/new");
    assert_eq!(new["params"]["cwd"], "/work");
    assert_eq!(new["params"]["mcpServers"], json!([]));
    let load = value(&encode_load_session(3, "s1", "/work"));
    assert_eq!(load["method"], "session/load");
    assert_eq!(load["params"]["sessionId"], "s1");
    let prompt = value(&encode_prompt(4, "s1", "hi \"you\"", false));
    assert_eq!(
        prompt["params"]["prompt"],
        json!([{"type":"text","text":"hi \"you\""}])
    );
    let cancel = value(&encode_cancel("s1"));
    assert_eq!(cancel["method"], "session/cancel");
    assert!(cancel.get("id").is_none());
}

#[test]
fn a_prompt_starting_with_a_slash_gets_a_zero_width_space_only_when_asked() {
    let plain = value(&encode_prompt(1, "s", "/help", false));
    assert_eq!(plain["params"]["prompt"][0]["text"], "/help");
    let escaped = value(&encode_prompt(1, "s", "/help", true));
    assert_eq!(escaped["params"]["prompt"][0]["text"], "\u{200b}/help");
    let not_a_command = value(&encode_prompt(1, "s", "hi /x", true));
    assert_eq!(not_a_command["params"]["prompt"][0]["text"], "hi /x");
}

#[test]
fn the_login_link_is_the_first_https_address_in_a_line() {
    assert_eq!(
        login_link("Open this link to sign in: https://accounts.example.test/o/auth?client=x"),
        Some("https://accounts.example.test/o/auth?client=x".to_string())
    );
    assert_eq!(login_link("no link here"), None);
    assert_eq!(login_link("see http://insecure.test"), None);
}

#[test]
fn the_stream_json_lines_an_update_becomes_parse_into_the_matching_events() {
    use micold_core::sessions::structured::acp::{
        assistant_line, delta_line, result_line, tool_result_line, tool_use_line,
    };
    use micold_core::sessions::structured::{parse_line, ContentBlock, Delta, StructuredEvent};

    let StructuredEvent::StreamDelta { delta, .. } = parse_line(&delta_line("Hi", false)) else {
        panic!("a delta");
    };
    assert_eq!(delta, Some(Delta::Text { text: "Hi".into() }));
    let StructuredEvent::Assistant { blocks, .. } = parse_line(&assistant_line("Hi", false)) else {
        panic!("an assistant message");
    };
    assert_eq!(blocks, vec![ContentBlock::Text { text: "Hi".into() }]);
    let StructuredEvent::Assistant { blocks, .. } =
        parse_line(&tool_use_line("c1", "Read", r#"{"a":1}"#))
    else {
        panic!("a tool call");
    };
    assert!(
        matches!(&blocks[0], ContentBlock::ToolUse { id, name, .. } if id == "c1" && name == "Read")
    );
    let StructuredEvent::User { blocks, .. } = parse_line(&tool_result_line("c1", "body", true))
    else {
        panic!("a tool result");
    };
    assert_eq!(
        blocks,
        vec![ContentBlock::ToolResult {
            tool_use_id: "c1".into(),
            content: "body".into(),
            is_error: true
        }]
    );
    let StructuredEvent::Result {
        subtype,
        is_error,
        usage,
        ..
    } = parse_line(&result_line("success", false, Some(7), "s1"))
    else {
        panic!("a result");
    };
    assert_eq!((subtype.as_str(), is_error), ("success", false));
    assert_eq!(usage.unwrap().input_tokens, Some(7));
}

#[test]
fn a_notice_survives_a_save_and_a_reload() {
    use micold_core::sessions::structured::{
        decode_events, encode_events, NoticeKind, SequencedEvent, StructuredEvent,
    };
    let event = StructuredEvent::Notice {
        kind: NoticeKind::AuthRequired,
        text: "Sign-in needed".into(),
    };
    let bytes = encode_events(
        0,
        &[SequencedEvent {
            seq: 1,
            event: event.clone(),
        }],
    );
    let (_, events) = decode_events(&bytes).expect("decodes");
    assert_eq!(events[0], event);
}
