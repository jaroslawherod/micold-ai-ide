//! #2740 T002 — the fake `agy` (`tests/fixtures/fake-agy/agy`) speaks the hand-written ACP exchange
//! of `specs/2740-antigravity-cli/contracts/agy-acp.md`. UNVERIFIED against the real binary: re-check
//! against the T001 recordings. These tests pin what the fake does, so the later session tests can
//! lean on it.
// unix-only: the fake `agy` is a `#!/bin/sh` script, spawned through `PermissionsExt` and Unix pipes.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-agy/agy")
}

/// A running `fake-agy acp` with its request log in `log`.
struct Fake {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    log: PathBuf,
    _dir: tempfile::TempDir,
}

impl Fake {
    fn start(env: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("requests.log");
        let mut child = Command::new("sh")
            .arg(script())
            .arg("acp")
            .env("FAKE_AGY_LOG", &log)
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("sh starts");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
            log,
            _dir: dir,
        }
    }

    fn send(&mut self, message: Value) {
        writeln!(self.stdin, "{message}").unwrap();
    }

    fn line(&mut self) -> Value {
        let mut line = String::new();
        let n = self.stdout.read_line(&mut line).unwrap();
        assert!(n > 0, "the fake closed its stdout");
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{line:?} is JSON: {e}"))
    }

    /// Messages up to and including the response to request `id`.
    fn until_response(&mut self, id: u64) -> Vec<Value> {
        let mut seen = Vec::new();
        loop {
            let message = self.line();
            let done = message.get("id") == Some(&json!(id)) && message.get("method").is_none();
            seen.push(message);
            if done {
                return seen;
            }
        }
    }

    fn call(&mut self, id: u64, method: &str, params: Value) -> Vec<Value> {
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        self.until_response(id)
    }

    fn new_session(&mut self, id: u64) -> String {
        let last = self
            .call(id, "session/new", json!({"cwd":"/w","mcpServers":[]}))
            .pop()
            .unwrap();
        last["result"]["sessionId"].as_str().unwrap().to_string()
    }

    fn prompt(&mut self, id: u64, session: &str, text: &str) -> Vec<Value> {
        self.call(
            id,
            "session/prompt",
            json!({"sessionId":session,"prompt":[{"type":"text","text":text}]}),
        )
    }

    fn logged(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }

    fn finish(self) -> (Option<i32>, String) {
        drop(self.stdin);
        let out = self.child.wait_with_output().unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).into(),
        )
    }
}

fn updates(messages: &[Value]) -> Vec<&str> {
    messages
        .iter()
        .filter(|m| m["method"] == "session/update")
        .filter_map(|m| m["params"]["update"]["sessionUpdate"].as_str())
        .collect()
}

#[test]
fn initialize_advertises_load_session_unless_told_not_to() {
    for (env, advertised) in [(vec![], true), (vec![("FAKE_AGY_NO_LOAD", "1")], false)] {
        let mut fake = Fake::start(&env);
        let reply = fake
            .call(
                1,
                "initialize",
                json!({"protocolVersion":1,"clientCapabilities":{}}),
            )
            .pop()
            .unwrap();
        let caps = &reply["result"]["agentCapabilities"];
        assert_eq!(reply["result"]["protocolVersion"], 1);
        assert_eq!(caps["loadSession"] == json!(true), advertised, "{reply}");
        assert!(caps["mcpCapabilities"].is_object(), "{reply}");
        assert!(fake.logged().contains("\"method\":\"initialize\""));
    }
}

/// The ACP backend's request ids are strings (`next_request_id`): the fake echoes one as written.
#[test]
fn a_string_request_id_is_echoed_as_a_string() {
    let mut fake = Fake::start(&[]);
    fake.send(json!({"jsonrpc":"2.0","id":"r-1","method":"initialize",
        "params":{"protocolVersion":1,"clientCapabilities":{}}}));
    let reply = fake.line();
    assert_eq!(reply["id"], json!("r-1"), "{reply}");
    assert_eq!(reply["result"]["protocolVersion"], 1, "{reply}");
}

#[test]
fn two_turns_run_on_one_process_and_session() {
    let mut fake = Fake::start(&[]);
    fake.call(1, "initialize", json!({"protocolVersion":1}));
    let session = fake.new_session(2);
    for (id, text) in [(3, "first"), (4, "second")] {
        let turn = fake.prompt(id, &session, text);
        let chunks = updates(&turn);
        assert!(chunks.contains(&"agent_message_chunk"), "{turn:?}");
        assert_eq!(turn.last().unwrap()["result"]["stopReason"], "end_turn");
        assert_eq!(turn[0]["params"]["sessionId"], session.as_str());
    }
    let log = fake.logged();
    assert_eq!(log.matches("\"method\":\"session/prompt\"").count(), 2);
    let (code, _) = fake.finish();
    assert_eq!(code, Some(0), "closing stdin ends the process cleanly");
}

#[test]
fn a_tool_turn_reports_the_call_and_its_completion() {
    let mut fake = Fake::start(&[]);
    fake.call(1, "initialize", json!({}));
    let session = fake.new_session(2);
    let turn = fake.prompt(3, &session, "use a tool please");
    let kinds = updates(&turn);
    let started = kinds
        .iter()
        .position(|k| *k == "tool_call")
        .expect("a call");
    let finished = kinds
        .iter()
        .position(|k| *k == "tool_call_update")
        .expect("an update");
    assert!(started < finished, "{kinds:?}");
    let done = turn
        .iter()
        .find(|m| m["params"]["update"]["sessionUpdate"] == "tool_call_update");
    assert_eq!(done.unwrap()["params"]["update"]["status"], "completed");
}

#[test]
fn a_permission_request_waits_for_the_clients_answer() {
    let mut fake = Fake::start(&[]);
    fake.call(1, "initialize", json!({}));
    let session = fake.new_session(2);
    fake.send(json!({"jsonrpc":"2.0","id":3,"method":"session/prompt",
        "params":{"sessionId":session,"prompt":[{"type":"text","text":"permit me"}]}}));
    let ask = loop {
        let message = fake.line();
        if message["method"] == "session/request_permission" {
            break message;
        }
    };
    let options = ask["params"]["options"].as_array().unwrap();
    let kinds: Vec<&str> = options.iter().filter_map(|o| o["kind"].as_str()).collect();
    assert!(
        kinds.contains(&"allow_once") && kinds.contains(&"reject_once"),
        "{kinds:?}"
    );
    fake.send(json!({"jsonrpc":"2.0","id":ask["id"],"result":
        {"outcome":{"outcome":"selected","optionId":"allow-once"}}}));
    let rest = fake.until_response(3);
    assert_eq!(rest.last().unwrap()["result"]["stopReason"], "end_turn");
    assert!(fake.logged().contains("\"optionId\":\"allow-once\""));
}

#[test]
fn a_cancel_ends_a_slow_turn_as_cancelled_and_keeps_the_process() {
    let mut fake = Fake::start(&[]);
    fake.call(1, "initialize", json!({}));
    let session = fake.new_session(2);
    fake.send(json!({"jsonrpc":"2.0","id":3,"method":"session/prompt",
        "params":{"sessionId":session,"prompt":[{"type":"text","text":"slow one"}]}}));
    assert_eq!(
        fake.line()["params"]["update"]["sessionUpdate"],
        "agent_message_chunk"
    );
    fake.send(json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":session}}));
    let rest = fake.until_response(3);
    assert_eq!(rest.last().unwrap()["result"]["stopReason"], "cancelled");
    let again = fake.prompt(4, &session, "still here");
    assert_eq!(again.last().unwrap()["result"]["stopReason"], "end_turn");
}

#[test]
fn a_signed_out_home_refuses_a_new_session_with_32000() {
    let mut fake = Fake::start(&[("FAKE_AGY_SIGNED_OUT", "1")]);
    fake.call(1, "initialize", json!({}));
    let reply = fake
        .call(2, "session/new", json!({"cwd":"/w","mcpServers":[]}))
        .pop()
        .unwrap();
    assert_eq!(reply["error"]["code"], -32000, "{reply}");
}

#[test]
fn loading_a_session_replays_history_first_and_an_unknown_id_is_32002() {
    let mut fake = Fake::start(&[("FAKE_AGY_REPLAY", "1")]);
    fake.call(1, "initialize", json!({}));
    let known = fake.new_session(2);
    let load = fake.call(
        3,
        "session/load",
        json!({"sessionId":known,"cwd":"/w","mcpServers":[]}),
    );
    assert!(
        updates(&load).contains(&"user_message_chunk"),
        "history replays: {load:?}"
    );
    assert!(updates(&load).contains(&"agent_message_chunk"), "{load:?}");
    assert!(
        load.last().unwrap().get("result").is_some(),
        "the response comes last"
    );
    let missing = fake
        .call(
            4,
            "session/load",
            json!({"sessionId":"nope","cwd":"/w","mcpServers":[]}),
        )
        .pop()
        .unwrap();
    assert_eq!(missing["error"]["code"], -32002, "{missing}");
    assert!(missing["error"]["message"]
        .as_str()
        .unwrap()
        .contains("nope"));
}

#[test]
fn a_crash_exits_non_zero_with_a_stderr_line_during_a_prompt() {
    let mut fake = Fake::start(&[("FAKE_AGY_CRASH", "1")]);
    fake.call(1, "initialize", json!({}));
    let session = fake.new_session(2);
    fake.send(json!({"jsonrpc":"2.0","id":3,"method":"session/prompt",
        "params":{"sessionId":session,"prompt":[{"type":"text","text":"boom"}]}}));
    let (code, stderr) = fake.finish();
    assert_eq!(code, Some(1));
    assert!(stderr.contains("fake agy crashed"), "{stderr}");
}

#[test]
fn version_and_login_are_faked_too() {
    let version = Command::new("sh")
        .arg(script())
        .arg("--version")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&version.stdout).contains("1.5.25"));

    let home = tempfile::tempdir().unwrap();
    let mut login = Command::new("sh")
        .arg(script())
        .args(["login", "--no-browser"])
        .env("GEMINI_HOME", home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(login.stdout.take().unwrap());
    let mut link = String::new();
    out.read_line(&mut link).unwrap();
    assert!(link.contains("https://"), "{link}");
    writeln!(login.stdin.take().unwrap(), "4/code-123").unwrap();
    assert!(login.wait().unwrap().success());
    let file = std::fs::read_to_string(home.path().join("oauth_creds.json")).unwrap();
    assert!(file.contains("4/code-123"));
}
