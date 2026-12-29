//! #3180 (FR-020, FR-012, FR-015): the real Claude Code and GitHub Copilot, started by the real daemon
//! as it starts every session, run the `micold` command in their shell tool without a permission
//! question, and were told of it before their first tool call. Only the model is replaced, by
//! `micold_e2e`'s; a prompt is added to what the daemon passes, for it has nobody to type one.
//!
//! In this mode a CLI cannot ask: a missing permission is a refused tool call, which a control run of
//! each shows. Needs the two programs in `MICOLD_REAL_CLI_DIR`; quickstart.md of the spec says how.
// unix-only: as `command_e2e`.
#![cfg(unix)]

#[path = "support/command_rig.rs"]
mod command_rig;
#[path = "support/daemon_process.rs"]
mod daemon_process;
#[path = "support/linked_daemon.rs"]
mod linked_daemon;
#[path = "../../micold-daemon/tests/support/mcp.rs"]
mod mcp;
#[path = "orchestrator/support.rs"]
mod support;
#[path = "orchestrator/ws_support.rs"]
mod ws_support;

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use micold_core::platform::mcp::command::AGENT_TEXT;
use micold_e2e::sessions::fake_model::{FakeModel, Rule};
use serde_json::{json, Value};

use command_rig::{sessions, Rig, COPILOT, WORKER};

const PROMPT: &str = "START-WORK";

#[derive(Clone, Copy)]
struct Cli {
    program: &'static str,
    session: u128,
    /// Its shell tool.
    tool: &'static str,
}

const CLAUDE: Cli = Cli {
    program: "claude",
    session: WORKER,
    tool: "Bash",
};
const COPILOT_CLI: Cli = Cli {
    program: "copilot",
    session: COPILOT,
    tool: "bash",
};

/// The real program behind the name that the daemon starts, with the prompt and the address of the
/// model. Without `allowed`, the permission it is given is one for another program.
///
/// Any other use of the program, such as the daemon's question who is signed in, goes through as it is.
/// The catalog's sessions have no conversation to resume: Claude Code gives the id to a new one, and
/// Copilot, which takes no id like the tests', makes one up. Nor does a test that itself runs in Claude
/// Code hand that session's variables on.
fn wrapper(cli: Cli, model: &str, allowed: bool, output: &Path) -> String {
    let dir = std::env::var_os("MICOLD_REAL_CLI_DIR").expect("MICOLD_REAL_CLI_DIR is set");
    let real = PathBuf::from(dir).join(cli.program);
    assert!(real.exists(), "no {}", real.display());
    let other = if allowed { "micold" } else { "another" };
    format!(
        r#"#!/bin/sh
case "$*" in *'(micold:*)'*) ;; *) exec '{real}' "$@" ;; esac
unset $(env | grep -o '^CLAUDE[A-Z0-9_]*')
export NO_PROXY=127.0.0.1 no_proxy=127.0.0.1
export ANTHROPIC_BASE_URL={model} ANTHROPIC_API_KEY=sk-ant-fake
export CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1
export COPILOT_OFFLINE=true COPILOT_PROVIDER_BASE_URL={model} COPILOT_PROVIDER_TYPE=anthropic
export COPILOT_PROVIDER_API_KEY=fake COPILOT_MODEL=claude-sonnet-4.5
left=$#
while [ "$left" -gt 0 ]; do
    argument=$1
    shift
    left=$((left - 1))
    case $argument in
        *'(micold:*)') argument="${{argument%%(*}}({other}:*)" ;;
        --resume) argument=--session-id ;;
        --resume=*) continue ;;
    esac
    set -- "$@" "$argument"
done
exec '{real}' -p '{PROMPT}' "$@" > '{output}' 2>&1 < /dev/null
"#,
        real = real.display(),
        output = output.display()
    )
}

/// What the model was asked: first, and with the answer of the shell tool.
struct Asked {
    first: String,
    with_result: String,
}

/// Start a session of `cli` whose model runs `line` in the shell.
async fn asked(cli: Cli, line: &str, allowed: bool) -> Asked {
    let dir = tempfile::tempdir().unwrap();
    let record = dir.path().join("requests");
    let rules: Vec<Rule> = serde_json::from_value(json!([{
        "last": PROMPT,
        "answer": {"tool": {"name": cli.tool, "input": {"command": line, "description": "run it"}}},
    }]))
    .unwrap();
    let model = FakeModel::new(rules, std::fs::File::create(&record).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || model.accept_loop(&listener));

    let output = dir.path().join("output");
    let programs = [(cli.program, wrapper(cli, &base, allowed, &output))];
    let rig = Rig::start(sessions(0), &programs, "").await;
    rig.start_session(cli.session).await;
    let started = Instant::now();
    loop {
        let text = std::fs::read_to_string(&record).unwrap();
        let mut requests = text
            .split_inclusive('\n')
            .filter(|line| line.ends_with('\n'));
        if let Some(with_result) = requests.clone().find(|r| r.contains("\"tool_result\"")) {
            return Asked {
                first: requests.next().unwrap().to_owned(),
                with_result: result_of(with_result),
            };
        }
        assert!(
            started.elapsed() < Duration::from_secs(90),
            "no tool ran; the CLI printed: {}",
            std::fs::read_to_string(&output).unwrap_or_default()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The tool's answer in a `request`.
fn result_of(request: &str) -> String {
    let request: Value = serde_json::from_str(request).unwrap();
    let messages = request["messages"].as_array().unwrap();
    let blocks = messages.iter().filter_map(|m| m["content"].as_array());
    let results = blocks.flatten().filter(|b| b["type"] == "tool_result");
    results.map(|block| block["content"].to_string()).collect()
}

async fn runs_without_a_question(cli: Cli) {
    let session = mcp::sid(cli.session).0.to_string();
    let run = asked(cli, "micold call whoami", true).await;
    assert!(run.with_result.contains(&session), "{}", run.with_result);
    assert!(run.first.contains(AGENT_TEXT), "told before the first call");

    let bare = asked(cli, "micold", true).await;
    assert!(
        bare.with_result.contains("Exit status"),
        "{}",
        bare.with_result
    );

    let filtered = asked(cli, "micold call list_sessions | head -c 12", true).await;
    assert!(
        filtered.with_result.contains("sessions"),
        "{}",
        filtered.with_result
    );

    let control = asked(cli, "micold call whoami", false).await;
    assert!(
        !control.with_result.contains(&session),
        "{}",
        control.with_result
    );
    let refused = control.with_result.to_lowercase();
    assert!(
        refused.contains("approval") || refused.contains("permission"),
        "{refused}"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs MICOLD_REAL_CLI_DIR"]
async fn claude_code_runs_the_command_without_a_question() {
    runs_without_a_question(CLAUDE).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs MICOLD_REAL_CLI_DIR"]
async fn copilot_runs_the_command_without_a_question() {
    runs_without_a_question(COPILOT_CLI).await;
}
