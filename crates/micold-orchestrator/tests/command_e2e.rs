//! #3180 (FR-019): an agent's shell calls Micold with the `micold` command. A real orchestrator, the
//! real daemon process linked to it, and per session a process that the daemon started: it finds
//! `micold` by name and runs what the test hands it. Each answer is compared with the MCP call's.
//! Its own target: it searches every process of the machine and measures time.
// unix-only: the link is a Unix socket and the stand-in CLI is a shell script.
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

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use micold_core::platform::mcp::command::{list_document, tool_document};
use serde_json::{json, Value};

use command_rig::{read_when_there, sessions, Rig, COORDINATOR, PI, WORKER};
use ws_support::Ws;

/// A stand-in CLI: it runs each `<n>.job` of its session's folder in its own shell, and leaves what
/// that printed and its exit status.
fn agent(jobs: &Path) -> String {
    format!(
        r#"#!/bin/sh
jobs='{}'/$(basename "$PWD")
mkdir -p "$jobs"
printf '%s\n' "$@" > "$jobs/arguments.tmp"
mv "$jobs/arguments.tmp" "$jobs/arguments"
while :; do
    for job in "$jobs"/*.job; do
        [ -f "$job" ] || continue
        run=${{job%.job}}
        mv "$job" "$run.sh"
        sh "$run.sh" > "$run.out" 2> "$run.err" < /dev/null
        echo $? > "$run.tmp"
        mv "$run.tmp" "$run.status"
    done
    sleep 0.05
done
"#,
        jobs.display()
    )
}

/// The rig with the stand-in as `claude` and `pi`, and where its sessions look for jobs.
struct Stand {
    rig: Rig,
    jobs: PathBuf,
    _jobs: tempfile::TempDir,
}

/// What a job printed, and its exit status.
struct Ran {
    status: i32,
    out: String,
    err: String,
}

impl Ran {
    fn json(&self) -> Value {
        assert_eq!((self.status, self.err.as_str()), (0, ""), "{}", self.out);
        serde_json::from_str(&self.out).unwrap()
    }

    /// The structured content of a call that failed with `status`.
    fn refusal(&self, status: i32) -> Value {
        assert_eq!(
            (self.status, self.out.as_str()),
            (status, ""),
            "{}",
            self.err
        );
        serde_json::from_str(&self.err).unwrap()
    }
}

/// A job handed to a session.
struct Job(PathBuf);

impl Job {
    async fn done(self) -> Ran {
        let read = |kind| std::fs::read_to_string(self.0.with_extension(kind)).unwrap();
        let status =
            read_when_there(&self.0.with_extension("status"), Duration::from_secs(90)).await;
        Ran {
            status: status.trim().parse().unwrap(),
            out: read("out"),
            err: read("err"),
        }
    }
}

impl Stand {
    async fn start(more: u128, config: &str) -> Self {
        Self::start_program(daemon_process::DAEMON_BIN.as_ref(), more, config).await
    }

    async fn start_program(daemon: &Path, more: u128, config: &str) -> Self {
        let _jobs = tempfile::tempdir().unwrap();
        let jobs = _jobs.path().to_owned();
        let programs = [("claude", agent(&jobs)), ("pi", agent(&jobs))];
        let rig = Rig::start_program(daemon, sessions(more), &programs, config).await;
        Self { rig, jobs, _jobs }
    }

    fn folder(&self, n: u128) -> PathBuf {
        self.jobs.join(match n {
            WORKER => "p",
            COORDINATOR => "coordinator",
            PI => "pi",
            other => panic!("no folder of {other}"),
        })
    }

    /// Start session `n`; the arguments its program got.
    async fn session(&self, n: u128) -> Vec<String> {
        self.rig.start_session(n).await;
        let file = self.folder(n).join("arguments");
        let text = read_when_there(&file, support::WITHIN).await;
        text.lines().map(str::to_owned).collect()
    }

    /// Hand session `n` a shell script.
    fn give(&self, n: u128, script: &str) -> Job {
        static JOBS: AtomicUsize = AtomicUsize::new(0);
        let run = self
            .folder(n)
            .join(JOBS.fetch_add(1, Ordering::Relaxed).to_string());
        std::fs::write(run.with_extension("new"), script).unwrap();
        std::fs::rename(run.with_extension("new"), run.with_extension("job")).unwrap();
        Job(run)
    }

    async fn run(&self, n: u128, script: &str) -> Ran {
        self.give(n, script).done().await
    }

    /// The MCP call of session `n`: its whole result.
    async fn mcp(&self, n: u128, tool: &str, args: Value) -> Value {
        let (addr, bearer) = self.rig.binding(n);
        mcp::call_tool(addr, &bearer, tool, args).await
    }

    async fn offer(&self, n: u128) -> Value {
        let (addr, bearer) = self.rig.binding(n);
        let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
        let (_, body) = mcp::post_mcp(addr, Some(&bearer), list).await;
        serde_json::from_str::<Value>(&body).unwrap()["result"].take()
    }
}

const BLOCKED: &str = "[session.role_rules]\nworker_create_worktree = \"block\"\n";

/// US1, US3, US2.1, SC-002: what a worker's agent reads, and what a rule refuses it.
#[tokio::test(flavor = "multi_thread")]
async fn a_sessions_own_process_gets_what_the_mcp_call_gives() {
    let stand = Stand::start(50, BLOCKED).await;
    let arguments = stand.session(WORKER).await;
    assert!(
        arguments.iter().any(|a| a == "Bash(micold:*)"),
        "{arguments:?}"
    );
    assert!(arguments.iter().any(|a| a.contains("`micold tools`")));

    let offer = stand.offer(WORKER).await;
    let list = stand.run(WORKER, "micold tools").await.json();
    assert_eq!(list, list_document(&offer).unwrap());
    for tool in list["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        let shown = stand.run(WORKER, &format!("micold tools {name}")).await;
        assert_eq!(shown.json(), tool_document(&offer, name).unwrap().unwrap());
    }

    for (script, tool, args) in [
        ("micold call whoami", "whoami", json!({})),
        ("micold call list_sessions", "list_sessions", json!({})),
        (
            "echo '{\"session\": \"nobody\"}' > in.json; micold call get_session - < in.json; \
             code=$?; rm in.json; exit $code",
            "get_session",
            json!({"session": "nobody"}),
        ),
        (
            "micold call create_worktree '{\"branch\": \"z\", \"name\": \"z\"}'",
            "create_worktree",
            json!({"branch": "z", "name": "z"}),
        ),
    ] {
        let ran = stand.run(WORKER, script).await;
        let mcp = stand.mcp(WORKER, tool, args).await;
        let same = if mcp["isError"] == true {
            ran.refusal(1)
        } else {
            ran.json()
        };
        assert_eq!(same, mcp["structuredContent"], "{script}");
        if tool == "create_worktree" {
            assert_eq!(same["error"]["code"], "worker_create_worktree");
        }
    }
    assert!(!stand.rig.has_worktree("z"));

    // SC-002: the one line of a list of more than 50 sessions that the agent wants.
    let whole = stand.mcp(WORKER, "list_sessions", json!({})).await;
    let rows = whole["structuredContent"]["sessions"].as_array().unwrap();
    assert!(rows.len() > 50, "{}", rows.len());
    let id = mcp::sid(1007).0.to_string();
    let mut refs = rows.iter().filter_map(|row| row["ref"].as_str());
    let wanted = refs.find(|name| name.ends_with(&id)).expect("listed");
    let script = format!("micold call list_sessions | grep -o '\"ref\":\"{wanted}\"'");
    let filtered = stand.run(WORKER, &script).await;
    assert_eq!(filtered.out, format!("\"ref\":\"{wanted}\"\n"));
    let text = whole["content"][0]["text"].as_str().unwrap();
    assert!(filtered.out.len() * 20 <= text.len(), "{}", text.len());

    // The reader of the output stops early: no crash message.
    let head = stand
        .run(WORKER, "micold call list_sessions | head -c 1")
        .await;
    assert_eq!((head.out.as_str(), head.err.as_str()), ("{", ""));
}

/// A window of the user.
async fn watching(stand: &Stand) -> Ws {
    let mut ws = stand.rig.api.client().await;
    ws.send(json!({"id": 1, "type": "subscribe"})).await;
    ws
}

/// The one confirmation shown to the user, once it is there.
async fn asked(ws: &mut Ws) -> Value {
    loop {
        let message = ws.next().await;
        if message["type"] == "confirmations" {
            if let Some(item) = message["items"].get(0) {
                return item.clone();
            }
        }
    }
}

async fn answer(ws: &mut Ws, item: &Value, allow: bool) {
    let answer = json!({"id": 2, "type": "answer_confirmation", "daemon": "proc",
        "prompt": item["id"], "allow": allow});
    let answered = ws.ask(answer).await;
    assert_eq!(answered["type"], "ok", "{answered}");
}

/// Every file under `dir` whose bytes hold `secret`.
fn files_with(dir: &Path, secret: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            found.extend(files_with(&entry.path(), secret));
        } else if kind.is_file() && holds(&entry.path(), secret) {
            found.push(entry.path());
        }
    }
    found
}

fn holds(file: &Path, secret: &str) -> bool {
    std::fs::read(file).is_ok_and(|bytes| {
        bytes
            .windows(secret.len())
            .any(|window| window == secret.as_bytes())
    })
}

/// The `cmdline` and `environ` files of all processes that hold `secret`, and how many processes run
/// the command.
#[cfg(target_os = "linux")]
fn processes_with(secret: &str) -> (Vec<PathBuf>, usize) {
    let (mut found, mut commands) = (Vec::new(), 0);
    for process in std::fs::read_dir("/proc").unwrap().flatten() {
        let is_pid = |name: &std::ffi::OsStr| name.as_encoded_bytes()[0].is_ascii_digit();
        if !is_pid(&process.file_name()) {
            continue;
        }
        let command = process.path().join("cmdline");
        commands += usize::from(holds(&command, "agent-tools"));
        for file in [command, process.path().join("environ")] {
            if holds(&file, secret) {
                found.push(file);
            }
        }
    }
    (found, commands)
}

/// US2.2, US2.3, US2.6, SC-005: the dialog in the browser, its answer, no answer in time, and no
/// credential anywhere while the command waits and after.
#[tokio::test(flavor = "multi_thread")]
async fn a_deletion_asks_the_user_and_follows_the_answer() {
    let stand = Stand::start(0, "").await;
    stand.session(WORKER).await;
    let mut ws = watching(&stand).await;
    let (_, secret) = stand.rig.binding(WORKER);

    let waiting = stand.give(
        WORKER,
        "micold call delete_worktree '{\"worktree\": \"x\"}'",
    );
    let item = asked(&mut ws).await;
    assert_eq!(item["operation"], "delete_worktree", "{item}");
    #[cfg(target_os = "linux")]
    {
        let (found, commands) = processes_with(&secret);
        assert_eq!(found, Vec::<PathBuf>::new());
        assert!(commands > 0, "the waiting command is among the processes");
    }
    assert!(stand.rig.has_worktree("x"));
    answer(&mut ws, &item, true).await;
    waiting.done().await.json();
    assert!(!stand.rig.has_worktree("x"));

    let waiting = stand.give(
        WORKER,
        "micold call delete_worktree '{\"worktree\": \"y\"}'",
    );
    asked(&mut ws).await;
    let unanswered = Instant::now();
    let pending = waiting.done().await.refusal(3);
    assert!(unanswered.elapsed() > Duration::from_secs(50));
    let confirmation = &pending["error"]["confirmation"];
    assert_eq!(confirmation["outcome"], "pending", "{pending}");
    assert!(stand.rig.has_worktree("y"));
    // The first window was not read for a minute; another one is shown the request too.
    let mut ws = watching(&stand).await;
    let item = asked(&mut ws).await;
    answer(&mut ws, &item, true).await;
    let again = format!(
        "micold call delete_worktree '{{\"worktree\": \"y\", \"confirmation_id\": {}}}'",
        confirmation["id"]
    );
    stand.run(WORKER, &again).await.json();
    assert!(!stand.rig.has_worktree("y"));

    // The search below covers the daemon's log, which has these calls.
    let log = stand.rig.log();
    assert!(log
        .lines()
        .any(|l| l.contains("tool call") && l.contains("op=delete_worktree")));
    let binding = stand.rig.binding_file(mcp::sid(WORKER));
    assert_eq!(files_with(stand.rig.dir.path(), &secret), [binding]);
    assert_eq!(files_with(&stand.jobs, &secret), Vec::<PathBuf>::new());
}

/// US2.5: a tool that the coordinator's rules always ask about, and that shows no dialog, is for the
/// MCP call, however the command line looks.
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_mcp_only_tools_name_the_mcp_call() {
    let stand = Stand::start(0, "").await;
    stand.session(COORDINATOR).await;
    for (script, tool, args) in [
        (
            "micold call delete_worktree '{\"project\": \"p\", \"worktree\": \"x\"}'",
            "delete_worktree",
            json!({"project": "p", "worktree": "x"}),
        ),
        (
            "t=close; micold call \"${t}_unit\" '{\"session\": \"s\"}'",
            "close_unit",
            json!({"session": "s"}),
        ),
    ] {
        let refusal = stand.run(COORDINATOR, script).await.refusal(1);
        assert_eq!(refusal["error"]["code"], "mcp_only", "{refusal}");
        let next = refusal["error"]["next"].as_str().unwrap();
        assert!(next.contains(&format!("mcp__micold__{tool}")), "{next}");
        // The MCP call is not refused for this; it reaches the orchestrator.
        let mcp = stand.mcp(COORDINATOR, tool, args).await;
        assert_ne!(mcp["structuredContent"]["error"]["code"], "mcp_only");
    }
    assert!(stand.rig.has_worktree("x"));
    let whoami = stand.run(COORDINATOR, "micold call whoami").await.json();
    let mcp = stand.mcp(COORDINATOR, "whoami", json!({})).await;
    assert_eq!(whoami, mcp["structuredContent"]);
}

/// US4.1: a session of a CLI that is not connected finds the command, which says so.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_is_not_connected_gets_a_clear_message() {
    // The start script shows what the daemon hands its own children.
    let own = tempfile::tempdir().unwrap();
    let (script, seen) = (own.path().join("start.sh"), own.path().join("seen"));
    let print = "printf '%s' \"${MICOLD_TOOLS_BINDING-unset}\"";
    std::fs::write(&script, format!("{print} > '{}'\n", seen.display())).unwrap();
    let config = format!("[startup]\nscript_file = '{}'\n", script.display());
    let stand = Stand::start(0, &config).await;
    let arguments = stand.session(PI).await;
    assert!(
        !arguments.join("\n").contains("micold tools"),
        "{arguments:?}"
    );
    for script in ["micold tools", "micold tools whoami", "micold call whoami"] {
        let refusal = stand.run(PI, script).await.refusal(1);
        assert_eq!(refusal["error"]["code"], "not_connected", "{refusal}");
        let message = refusal["error"]["message"].as_str().unwrap();
        assert!(message.contains("not connected to Micold's tools"));
    }
    // The rig starts the daemon with another session's binding, which it drops.
    assert_eq!(std::fs::read_to_string(&seen).unwrap(), "unset");
    assert_eq!(stand.run(PI, print).await.out, "unset");
    let usage = stand.run(PI, "micold").await;
    assert_eq!((usage.status, usage.err.as_str()), (0, ""));
    assert!(usage.out.contains("Exit status"), "{}", usage.out);
}

/// The daemon's program is replaced while it runs, as an update does.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_started_after_an_update_of_the_program_has_the_command() {
    let dir = daemon_process::program_dir();
    let program = dir.path().join("micold-daemon");
    daemon_process::link_program(&program);
    let stand = Stand::start_program(&program, 0, "").await;
    daemon_process::link_program(&program);
    stand.session(WORKER).await;
    let whoami = stand.run(WORKER, "micold call whoami").await.json();
    assert_eq!(whoami["session"], mcp::sid(WORKER).0.to_string());
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort_unstable();
    times[times.len() / 2]
}

/// SC-006, over medians of ten calls each way.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_call_takes_at_most_half_a_second_longer() {
    let stand = Stand::start(0, "").await;
    stand.session(WORKER).await;
    let script = "for n in 1 2 3 4 5 6 7 8 9 10; do\n\
         a=$(date +%s%N); micold call whoami > /dev/null || exit 1; b=$(date +%s%N)\n\
         echo $((b - a))\ndone";
    let ran = stand.run(WORKER, script).await;
    assert_eq!((ran.status, ran.err.as_str()), (0, ""));
    let command: Vec<Duration> = ran
        .out
        .lines()
        .map(|nanos| Duration::from_nanos(nanos.parse().unwrap()))
        .collect();
    assert_eq!(command.len(), 10);
    let mut mcp = Vec::new();
    for _ in 0..10 {
        let started = Instant::now();
        stand.mcp(WORKER, "whoami", json!({})).await;
        mcp.push(started.elapsed());
    }
    let (command, mcp) = (median(command), median(mcp));
    assert!(
        command <= mcp + Duration::from_millis(500),
        "{command:?} against {mcp:?}"
    );
}
