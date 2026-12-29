//! A stand-in for the Anthropic messages API (#3060; tests only, never in a release image): it answers
//! Claude Code by a script and records each request, so a test reads what a session really sent.
//!
//!   micold-fake-model --script <rules.json> --record <requests.jsonl> [--listen 127.0.0.1:8090]
//!
//! The script is a JSON array of rules, and the first that matches a request answers it. A rule names texts that must
//! stand in the system prompt (`system`) and in the last message of the user (`last`), each optional, and its `answer`
//! says something or calls a tool; `usage` gives the token figures it reports (one in and one out without it):
//!
//! ```json
//! [ { "last": "start", "answer": { "tool": { "name": "Bash", "input": { "command": "true" } } } },
//!   { "system": "You review", "answer": { "text": "no findings" } } ]
//! ```
//!
//! No state is kept, so side requests of the CLI cannot shift the answers; a request that no rule matches is answered `ok`.
//! The record is one line for each `POST /v1/messages`, the request's body as it came.
//!
//! The fake GitHub answers the same requests by the same rules ([`respond`]), for the sessions on kind.

use std::fs::File;
use std::io::Write as _;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::trackers::fake_github::read_request;

/// One answer of the script, and the requests it is for.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    system: Option<String>,
    last: Option<String>,
    answer: Answer,
    /// The token figures the answer reports; one token in and one out without them.
    usage: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Answer {
    Tool { name: String, input: Value },
    Text(String),
}

/// The server: its script and the file it records to.
#[derive(Clone)]
pub struct FakeModel {
    rules: Arc<Vec<Rule>>,
    record: Arc<Mutex<File>>,
}

impl FakeModel {
    pub fn new(rules: Vec<Rule>, record: File) -> Self {
        Self {
            rules: Arc::new(rules),
            record: Arc::new(Mutex::new(record)),
        }
    }

    pub fn accept_loop(&self, listener: &TcpListener) {
        for stream in listener.incoming().flatten() {
            let fake = self.clone();
            std::thread::spawn(move || fake.serve(stream));
        }
    }

    fn serve(&self, mut stream: TcpStream) {
        let Some(request) = read_request(&mut stream) else {
            return;
        };
        let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
        let path = request.path();
        let (status, kind, answer) = if request.method == "POST" {
            if path == MESSAGES {
                self.write_down(&body);
            }
            respond(&self.rules, path, &body)
        } else {
            (404, "application/json", "{}".to_owned())
        };
        let reason = if status == 200 { "OK" } else { "Not Found" };
        let _ = write!(
            stream,
            "HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
            answer.len()
        );
    }

    fn write_down(&self, body: &Value) {
        let mut record = self.record.lock().unwrap_or_else(PoisonError::into_inner);
        writeln!(record, "{body}").expect("write the record");
    }
}

/// Where a session asks the model.
pub const MESSAGES: &str = "/v1/messages";

/// The answer to a `POST` of `body` to `path` by `rules`: its status, its kind and the text.
pub fn respond(rules: &[Rule], path: &str, body: &Value) -> (u16, &'static str, String) {
    const JSON: &str = "application/json";
    match path {
        MESSAGES => {
            let rule = rule(rules, body);
            let usage = rule.and_then(|rule| rule.usage.as_ref());
            let message = message(body, block(rule), usage);
            if body["stream"] == json!(true) {
                (200, "text/event-stream", events(&message))
            } else {
                (200, JSON, message.to_string())
            }
        }
        "/v1/messages/count_tokens" => (200, JSON, json!({"input_tokens": 1}).to_string()),
        _ => (404, JSON, "{}".to_owned()),
    }
}

/// The first rule that matches the request.
fn rule<'a>(rules: &'a [Rule], body: &Value) -> Option<&'a Rule> {
    let system = texts(&body["system"]);
    // The CLI may put a system message behind the user's.
    let last = body["messages"]
        .as_array()
        .and_then(|all| all.iter().rfind(|message| message["role"] == "user"));
    let last = last.map(texts).unwrap_or_default();
    let has = |wanted: &Option<String>, text: &str| {
        wanted.as_ref().is_none_or(|w| text.contains(w.as_str()))
    };
    let mut rules = rules.iter();
    rules.find(|rule| has(&rule.system, &system) && has(&rule.last, &last))
}

/// The content block the matching rule answers with.
fn block(rule: Option<&Rule>) -> Value {
    match rule.map(|rule| &rule.answer) {
        Some(Answer::Tool { name, input }) => {
            json!({"type": "tool_use", "id": unique("toolu_fake"), "name": name, "input": input})
        }
        Some(Answer::Text(text)) => json!({"type": "text", "text": text}),
        None => json!({"type": "text", "text": "ok"}),
    }
}

/// An id of its own for each answer: the CLI takes two messages, or two tool calls, of one id for the same.
fn unique(kind: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("{kind}_{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Every text in a value, a line each: the strings themselves, not their JSON form.
fn texts(value: &Value) -> String {
    match value {
        Value::String(text) => format!("{text}\n"),
        Value::Array(items) => items.iter().map(texts).collect(),
        Value::Object(fields) => fields.values().map(texts).collect(),
        _ => String::new(),
    }
}

fn message(request: &Value, block: Value, usage: Option<&Value>) -> Value {
    let reason = if block["type"] == "tool_use" {
        "tool_use"
    } else {
        "end_turn"
    };
    json!({
        "id": unique("msg_fake"), "type": "message", "role": "assistant", "model": request["model"],
        "content": [block], "stop_reason": reason, "stop_sequence": null,
        "usage": usage.cloned().unwrap_or_else(|| json!({"input_tokens": 1, "output_tokens": 1})),
    })
}

/// The message as the API streams it.
fn events(message: &Value) -> String {
    let mut start = message.clone();
    start["content"] = json!([]);
    start["stop_reason"] = Value::Null;
    let block = &message["content"][0];
    let (empty, delta) = if block["type"] == "tool_use" {
        let mut empty = block.clone();
        empty["input"] = json!({});
        let input = block["input"].to_string();
        (
            empty,
            json!({"type": "input_json_delta", "partial_json": input}),
        )
    } else {
        (
            json!({"type": "text", "text": ""}),
            json!({"type": "text_delta", "text": block["text"]}),
        )
    };
    [
        json!({"type": "message_start", "message": start}),
        json!({"type": "content_block_start", "index": 0, "content_block": empty}),
        json!({"type": "content_block_delta", "index": 0, "delta": delta}),
        json!({"type": "content_block_stop", "index": 0}),
        json!({"type": "message_delta", "delta": {"stop_reason": message["stop_reason"], "stop_sequence": null},
               "usage": {"output_tokens": message["usage"]["output_tokens"]}}),
        json!({"type": "message_stop"}),
    ]
    .iter()
    .map(|event| format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap_or_default()))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read as _;

    const SCRIPT: &str = r#"[
        {"system": "You review", "answer": {"text": "no findings"}},
        {"last": "start", "answer": {"tool": {"name": "Bash", "input": {"command": "true"}}}},
        {"last": "ended", "answer": {"text": "all done"}},
        {"last": "costly", "answer": {"text": "done"}, "usage":
            {"input_tokens": 5, "output_tokens": 70, "cache_read_input_tokens": 900,
             "cache_creation_input_tokens": 30}}
    ]"#;

    /// Post `body` to a server of its own; its answer and what it recorded.
    fn ask(path: &str, body: &Value) -> (String, String) {
        let dir = tempfile::tempdir().unwrap();
        let record = dir.path().join("requests.jsonl");
        let rules = serde_json::from_str(SCRIPT).unwrap();
        let fake = FakeModel::new(rules, File::create(&record).unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        std::thread::spawn(move || fake.accept_loop(&listener));
        let body = body.to_string();
        write!(
            stream,
            "POST {path} HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        (answer, std::fs::read_to_string(&record).unwrap())
    }

    fn user(text: &str) -> Value {
        json!({"role": "user", "content": [{"type": "text", "text": text}]})
    }

    #[test]
    fn the_first_rule_that_matches_answers_and_the_request_is_recorded() {
        let body = json!({"model": "m", "system": "You review", "messages": [user("start")]});
        let (answer, record) = ask("/v1/messages?beta=true", &body);
        assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
        assert!(answer.contains(r#""text":"no findings""#), "{answer}");
        assert_eq!(serde_json::from_str::<Value>(&record).unwrap(), body);
    }

    #[test]
    fn a_tool_call_is_streamed_with_its_input() {
        let body = json!({"model": "m", "stream": true, "messages": [user("start")]});
        let (answer, _) = ask("/v1/messages", &body);
        assert!(answer.contains("event: content_block_start"), "{answer}");
        assert!(answer.contains(r#""name":"Bash""#), "{answer}");
        assert!(
            answer.contains(r#""partial_json":"{\"command\":\"true\"}""#),
            "{answer}"
        );
        assert!(answer.contains(r#""stop_reason":"tool_use""#), "{answer}");
        assert!(answer.ends_with("\n\n"), "{answer}");
    }

    #[test]
    fn two_answers_never_share_an_id() {
        let body = json!({"model": "m", "messages": [user("start")]});
        let ids = |answer: String| {
            let message: Value = serde_json::from_str(answer.lines().last().unwrap()).unwrap();
            [message["id"].clone(), message["content"][0]["id"].clone()]
        };
        let (first, second) = (
            ids(ask("/v1/messages", &body).0),
            ids(ask("/v1/messages", &body).0),
        );
        assert!(
            first[0] != second[0] && first[1] != second[1],
            "{first:?} {second:?}"
        );
    }

    #[test]
    fn last_is_the_last_message_of_the_user_only() {
        let system = json!({"role": "system", "content": "start"});
        let body = json!({"model": "m", "messages": [user("start"), user("it ended"), system]});
        let (answer, _) = ask("/v1/messages", &body);
        assert!(answer.contains("all done"), "{answer}");
    }

    #[test]
    fn a_request_without_a_rule_is_answered_ok_and_another_path_is_not_found() {
        let body = json!({"model": "m", "messages": [user("a title, please")]});
        assert!(ask("/v1/messages", &body).0.contains(r#""text":"ok""#));
        let (answer, record) = ask("/api/other", &body);
        assert!(answer.starts_with("HTTP/1.1 404"), "{answer}");
        assert_eq!(record, "");
    }

    #[test]
    fn a_rule_reports_the_usage_it_names() {
        let body = json!({"model": "m", "messages": [user("costly")]});
        let message: Value =
            serde_json::from_str(ask("/v1/messages", &body).0.lines().last().unwrap()).unwrap();
        let named = json!({"input_tokens": 5, "output_tokens": 70,
            "cache_read_input_tokens": 900, "cache_creation_input_tokens": 30});
        assert_eq!(message["usage"], named);
        let mut streamed = body.clone();
        streamed["stream"] = json!(true);
        let (answer, _) = ask("/v1/messages", &streamed);
        let data = |kind: &str| -> Value {
            let of = |line: &str| serde_json::from_str::<Value>(line.strip_prefix("data: ")?).ok();
            let found = answer
                .lines()
                .filter_map(of)
                .find(|event| event["type"] == kind);
            found.expect(kind)
        };
        assert_eq!(data("message_start")["message"]["usage"], named);
        assert_eq!(data("message_delta")["usage"], json!({"output_tokens": 70}));
    }

    #[test]
    fn a_misspelt_rule_is_refused() {
        for script in [
            r#"[{"lst": "x", "answer": {"text": "y"}}]"#,
            r#"[{"last": "x"}]"#,
        ] {
            assert!(
                serde_json::from_str::<Vec<Rule>>(script).is_err(),
                "{script}"
            );
        }
    }
}
