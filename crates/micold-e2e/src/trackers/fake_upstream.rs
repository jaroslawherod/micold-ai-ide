//! A fake upstream MCP server for the kind e2e (#2175 M17, FR-037 to FR-043; tests only), served by
//! the fake GitHub's listener under `/mcp/<name>` so no extra pod or image is needed.
//!
//! It wants the credential the relay adds in the `X-Api-Key` header: a value starting with
//! `fake-upstream-good` is accepted, anything else (or none) gets `401`, and a request carrying an
//! `Authorization` header gets `400`, because the relay must drop the agent's own. It is stateful as
//! the MCP streamable HTTP transport is: `initialize` returns an `Mcp-Session-Id`, and any other call
//! without it gets `400`. `GET /__requests` (the fake GitHub's log) lists every call with the
//! credential it carried, so a test can say which value reached the upstream.

use serde_json::{json, Value};

/// The credential header the e2e stores the upstream with.
pub const CREDENTIAL_HEADER: &str = "x-api-key";
/// A credential value this upstream accepts starts with this.
pub const GOOD_PREFIX: &str = "fake-upstream-good";
/// The session id `initialize` hands out.
pub const SESSION_ID: &str = "fake-upstream-session-1";

/// What the upstream says to one call.
pub struct Answer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

fn answer(status: u16, body: Value) -> Answer {
    Answer {
        status,
        headers: vec![("Content-Type".into(), "application/json".into())],
        body,
    }
}

/// The answer to a `method` call with these headers and body.
pub fn respond(method: &str, header: impl Fn(&str) -> Option<String>, body: &[u8]) -> Answer {
    let key = header(CREDENTIAL_HEADER).unwrap_or_default();
    if !key.starts_with(GOOD_PREFIX) {
        return answer(401, json!({"error": "missing or wrong credential"}));
    }
    if header("authorization").is_some() {
        return answer(
            400,
            json!({"error": "the agent's own Authorization reached the upstream"}),
        );
    }
    if method != "POST" {
        return answer(405, json!({"error": "POST only"}));
    }
    let call: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let id = call["id"].clone();
    match call["method"].as_str() {
        Some("initialize") => {
            let mut reply = answer(
                200,
                json!({"jsonrpc":"2.0","id":id,"result":{
                    "protocolVersion":"2025-03-26","capabilities":{"tools":{}},
                    "serverInfo":{"name":"fake-upstream","version":"1"}}}),
            );
            reply
                .headers
                .push(("Mcp-Session-Id".into(), SESSION_ID.into()));
            reply
        }
        _ if header("mcp-session-id").as_deref() != Some(SESSION_ID) => {
            answer(400, json!({"error": "no Mcp-Session-Id: initialize first"}))
        }
        Some("tools/list") => answer(
            200,
            json!({"jsonrpc":"2.0","id":id,"result":{"tools":[
                {"name":"ping","description":"answers pong","inputSchema":{"type":"object"}}]}}),
        ),
        Some("tools/call") => answer(
            200,
            json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":"pong"}]}}),
        ),
        _ => answer(202, Value::Null),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| (*v).to_owned())
        }
    }

    const INIT: &[u8] = br#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#;
    const LIST: &[u8] = br#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#;

    #[test]
    fn a_call_without_the_credential_is_refused_and_one_with_it_starts_a_session() {
        assert_eq!(respond("POST", headers(&[]), INIT).status, 401);
        let wrong = [("X-Api-Key", "nope")];
        assert_eq!(respond("POST", headers(&wrong), INIT).status, 401);
        let good = [("X-Api-Key", "fake-upstream-good-1")];
        let init = respond("POST", headers(&good), INIT);
        assert_eq!(init.status, 200);
        assert!(init
            .headers
            .iter()
            .any(|(k, v)| k == "Mcp-Session-Id" && v == SESSION_ID));
    }

    #[test]
    fn a_later_call_needs_the_session_id_and_the_agents_own_authorization_is_refused() {
        let good = [("X-Api-Key", "fake-upstream-good-1")];
        assert_eq!(respond("POST", headers(&good), LIST).status, 400);
        let with_session = [
            ("X-Api-Key", "fake-upstream-good-1"),
            ("Mcp-Session-Id", SESSION_ID),
        ];
        assert_eq!(respond("POST", headers(&with_session), LIST).status, 200);
        let leaked = [
            ("X-Api-Key", "fake-upstream-good-1"),
            ("Authorization", "Bearer agent-token"),
        ];
        assert_eq!(respond("POST", headers(&leaked), INIT).status, 400);
    }
}
