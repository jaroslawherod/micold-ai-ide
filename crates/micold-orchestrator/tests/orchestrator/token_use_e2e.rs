//! #3141 end to end (T046): a real orchestrator, the worker's real daemon and its collector over
//! their real link, and a stand-in `claude` that writes the transcript of each turn.
//!
//! The stand-in answers three turns: the brief (the plan), the answer to a question (the
//! implementation) and the message that brings a failed check back (the CI fixes).

use std::path::Path;

use super::*;
use crate::ws_support::Ws;

/// Texts that stand in the prompts, files, outputs and commands of the turns, and in no record.
const MARKERS: [&str; 4] = [
    "zz-secret-prompt",
    "zz-secret-file",
    "zz-secret-output",
    "zz-secret-command",
];

/// The tokens of each turn's requests, the sum of what its `result` reports.
const PLAN: u64 = 110 + 15_000 + 3_100 + 130;
const IMPLEMENTATION: u64 = 20 + 500 + 15_100 + 40;
const CI_FIXES: u64 = 30 + 600 + 15_600 + 60;

fn user(id: &str, content: Value) -> Value {
    json!({"type": "user", "uuid": id, "timestamp": "__NOW__", "sessionId": "__SESSION__",
        "cwd": "__CWD__", "message": {"role": "user", "content": content}})
}

fn attachment(id: &str, attachment: Value) -> Value {
    json!({"type": "attachment", "uuid": id, "timestamp": "__NOW__", "sessionId": "__SESSION__",
        "attachment": attachment})
}

fn assistant(id: &str, content: Value, usage: [u64; 4]) -> Value {
    let [input, written, read, output] = usage;
    json!({"type": "assistant", "timestamp": "__NOW__", "sessionId": "__SESSION__",
        "message": {"id": id, "model": "claude-sonnet-5", "role": "assistant", "content": content,
            "usage": {"input_tokens": input, "cache_creation_input_tokens": written,
                "cache_read_input_tokens": read, "output_tokens": output}}})
}

/// The `result` of a turn, with what the conversation used so far.
fn result(totals: [u64; 4]) -> Value {
    let [input, written, read, output] = totals;
    json!({"type": "result", "subtype": "success", "is_error": false, "num_turns": 1,
        "result": "done", "session_id": "__SESSION__",
        "modelUsage": {"claude-sonnet-5": {"inputTokens": input, "outputTokens": output,
            "cacheReadInputTokens": read, "cacheCreationInputTokens": written}}})
}

/// The first turn: the harness of the session, a large file read and a command.
fn first_turn() -> Vec<Value> {
    let file = format!("zz-secret-file {}", "x".repeat(40_000));
    let tools = json!([
        {"name": "mcp__micold__report_pr", "description": "d".repeat(600)},
        {"name": "Read", "description": "d".repeat(600)},
    ]);
    vec![
        user("u1", json!("zz-secret-prompt __MESSAGE__")),
        attachment(
            "a1",
            json!({"type": "instructions", "files": [{"path": "__CWD__/CLAUDE.md",
                "type": "Project", "content": "c".repeat(3_000)}]}),
        ),
        attachment(
            "a2",
            json!({"type": "hook_additional_context", "hookName": "SessionStart",
                "content": ["h".repeat(500)]}),
        ),
        assistant(
            "msg_p1",
            json!([
                {"type": "tool_use", "id": "toolu_read", "name": "Read",
                    "input": {"file_path": "__CWD__/big.txt"}},
                {"type": "tool_use", "id": "toolu_bash", "name": "Bash",
                    "input": {"command": "git log zz-secret-command"}},
            ]),
            [100, 3_000, 0, 50],
        ),
        attachment("a3", json!({"type": "prompt_snapshot", "tools": tools})),
        user(
            "u2",
            json!([{"type": "tool_result", "tool_use_id": "toolu_read", "content": file}]),
        ),
        user(
            "u3",
            json!([{"type": "tool_result", "tool_use_id": "toolu_bash",
                "content": "zz-secret-output"}]),
        ),
        assistant(
            "msg_p2",
            json!([{"type": "text", "text": "planned"}]),
            [10, 12_000, 3_100, 80],
        ),
        result([110, 15_000, 3_100, 130]),
    ]
}

fn second_turn() -> Vec<Value> {
    vec![
        user("u4", json!("__MESSAGE__")),
        assistant(
            "msg_i1",
            json!([{"type": "text", "text": "built"}]),
            [20, 500, 15_100, 40],
        ),
        result([130, 15_500, 18_200, 170]),
    ]
}

fn third_turn() -> Vec<Value> {
    vec![
        user("u5", json!("__MESSAGE__")),
        assistant(
            "msg_c1",
            json!([{"type": "text", "text": "fixed"}]),
            [30, 600, 15_600, 60],
        ),
        result([160, 16_100, 33_800, 230]),
    ]
}

/// The prepared conversations in a folder of their own, outside every worktree.
struct Turns3 {
    dir: tempfile::TempDir,
}

impl Turns3 {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let turns = [
            ("t1", first_turn()),
            ("t2", second_turn()),
            ("t3", third_turn()),
        ];
        for (name, lines) in turns {
            let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        Self { dir }
    }

    fn file(&self, name: &str) -> String {
        self.dir.path().join(name).display().to_string()
    }

    /// A turn of the stand-in for each message, in this order.
    fn script(&self) -> String {
        ["t1", "t2", "t3"]
            .map(|name| format!("turn {}\n", self.file(name)))
            .concat()
    }
}

/// The token use of `subject`, as a browser reads it.
async fn token_use(ws: &mut Ws, kind: &str, id: &str) -> Value {
    let asked = json!({"id": 1, "type": "get_token_use",
        "subject": {"kind": kind, "id": id}, "period": "all"});
    let said = ws.ask(asked).await;
    assert_eq!(said["type"], "token_use", "{said}");
    said["view"].clone()
}

/// The view of `task` once it has `total` tokens; within the 30 s of US1.5.
async fn view_of(stand: &Stand, task: &str, total: u64) -> Value {
    let mut last = Value::Null;
    let mut ws = stand.api.client().await;
    let read = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            last = token_use(&mut ws, "task", task).await;
            if last["total"]["total"] == total {
                return;
            }
            tokio::time::sleep(LOOK * 25).await;
        }
    });
    read.await
        .unwrap_or_else(|_| panic!("not {total} tokens within 30 s: {last}"));
    last
}

/// The rows of `view[list]` whose `key` is `value`.
fn row<'a>(view: &'a Value, list: &str, key: &str, value: &str) -> &'a Value {
    let rows = view[list].as_array().unwrap_or_else(|| panic!("{view}"));
    let found = rows.iter().find(|r| r[key] == value);
    found.unwrap_or_else(|| panic!("no {value} in {list}: {view}"))
}

fn sum(rows: &Value) -> u64 {
    let rows = rows.as_array().unwrap();
    rows.iter()
        .map(|r| r["figures"]["total"].as_u64().unwrap())
        .sum()
}

/// The names of the parts under a source.
fn items<'a>(view: &'a Value, source: &str) -> Vec<&'a str> {
    let items = row(view, "sources", "source", source)["items"].as_array();
    let items = items.unwrap_or_else(|| panic!("{view}"));
    items.iter().map(|i| i["part"].as_str().unwrap()).collect()
}

/// The worker records its plan and asks, and the answer's message starts its next turn.
async fn to_implementation(stand: &Stand, office: &Office, worker: &WorkerRecord) {
    let says = async |tool: &str, args: Value| stand.worker_says(worker, tool, args).await.unwrap();
    says("record_plan", json!({"plan": "do it"})).await;
    let ask = json!({"subject": "Which port?", "request_id": "q1"});
    says("ask_coordinator", ask).await;
    let inbox = stand.call(office, "read_inbox", json!({})).await.unwrap();
    assert!(inbox.to_string().contains("Which port?"), "{inbox}");
    let answer = json!({"request_id": "q1", "text": "Port 80."});
    stand.call(office, "answer_question", answer).await.unwrap();
}

/// The worker reads and acknowledges its inbox, so that the next message is told to it.
async fn reads_inbox(stand: &Stand, worker: &WorkerRecord) {
    fn ids(value: &Value, found: &mut Vec<Value>) {
        match value {
            Value::Object(fields) => {
                found.extend(fields.get("id").cloned());
                fields.values().for_each(|v| ids(v, found));
            }
            Value::Array(items) => items.iter().for_each(|v| ids(v, found)),
            _ => {}
        }
    }
    let inbox = stand.worker_says(worker, "read_inbox", json!({})).await;
    let mut found = Vec::new();
    ids(&inbox.unwrap(), &mut found);
    let ack = json!({ "ack": found });
    stand.worker_says(worker, "read_inbox", ack).await.unwrap();
}

/// A commit on the worker's branch, so that there is something to report.
fn commit(stand: &Stand, worker: &WorkerRecord, name: &str) {
    let at = stand.worktree(worker);
    std::fs::write(at.join(name), name).unwrap();
    git(&at, &["add", name]);
    git(&at, &["commit", "-qm", name]);
}

/// Every file under `dir` but those of the pods, which hold the transcripts themselves.
fn files(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, found);
        } else if path.is_file() {
            found.push(path);
        }
    }
}

/// US1.1 to US1.5 (two workers in turn, US1.6, is `view.rs`'s): a task's figures show while it
/// runs, its CI fixes are apart, the parts add up to the total, and they stay after the worker's
/// release and a restart.
#[tokio::test(flavor = "multi_thread")]
async fn a_released_workers_task_keeps_its_figures() {
    let turns = Turns3::new();
    released_and_restarted(&turns).await;
}

/// The run of US1: plan, implementation, a failed check, fix, merge, the worker's release and a
/// restart. The task's figures, the same before and after it.
async fn released_and_restarted(turns: &Turns3) -> (Stand, String, Value) {
    let (stand, office) = Stand::with_office_scripted(&turns.script()).await;
    let (worker, task) = stand.briefed(&office).await;
    view_of(&stand, &task, PLAN).await;

    to_implementation(&stand, &office, &worker).await;
    view_of(&stand, &task, PLAN + IMPLEMENTATION).await;
    reads_inbox(&stand, &worker).await;

    commit(&stand, &worker, "one");
    let red = json!({"checks": [{"name": "test", "conclusion": "FAILURE"}]});
    stand.reports(&worker, 7, red).await;
    let total = PLAN + IMPLEMENTATION + CI_FIXES;
    view_of(&stand, &task, total).await;

    commit(&stand, &worker, "two");
    let green = json!({"checks": [{"name": "test", "conclusion": "SUCCESS"}]});
    stand.reports(&worker, 7, green).await;
    stand.is_merged(&office, &worker, 7).await;

    let view = view_of(&stand, &task, total).await;
    assert_eq!(sum(&view["parts"]), total, "{view}");
    assert_eq!(sum(&view["rows"]), total, "{view}");
    assert_eq!(view["rows"].as_array().unwrap().len(), 1, "{view}");
    let of = |part| row(&view, "parts", "part", part)["figures"]["total"].clone();
    assert_eq!(of("plan"), PLAN);
    assert_eq!(of("implementation"), IMPLEMENTATION);
    assert_eq!(of("ci_fixes"), CI_FIXES);
    assert_eq!(row(&view, "parts", "part", "ci_fixes")["round"], 1);
    assert_eq!(view["incomplete"], json!([]), "{view}");

    let stand = stand.restart().await;
    let mut ws = stand.api.client().await;
    assert_eq!(token_use(&mut ws, "task", &task).await, view);
    (stand, task, view)
}

/// US2.1 to US2.3 and SC-007: the four sources add up to the reported total, each part marked as
/// estimated, and no text of the session is in the orchestrator's store.
#[tokio::test(flavor = "multi_thread")]
async fn the_sources_sum_to_the_reported_total() {
    let turns = Turns3::new();
    let (stand, office) = Stand::with_office_scripted(&turns.script()).await;
    let (worker, task) = stand.briefed(&office).await;
    view_of(&stand, &task, PLAN).await;
    to_implementation(&stand, &office, &worker).await;
    let view = view_of(&stand, &task, PLAN + IMPLEMENTATION).await;

    assert_eq!(sum(&view["sources"]), PLAN + IMPLEMENTATION, "{view}");
    for source in view["sources"].as_array().unwrap() {
        assert_eq!(
            sum(&source["items"]),
            source["figures"]["total"],
            "{source}"
        );
        for item in source["items"].as_array().unwrap() {
            assert_eq!(item["estimated"], true, "{item}");
        }
    }
    let micold = items(&view, "micold");
    for part in ["role_prompt", "tool", "runtime_messages"] {
        assert!(micold.contains(&part), "{part}: {view}");
    }
    let harness = items(&view, "harness");
    for part in ["instructions", "hook"] {
        assert!(harness.contains(&part), "{part}: {view}");
    }
    assert!(items(&view, "conversation").contains(&"tool_outputs"));

    let mut stored = Vec::new();
    files(stand.dir(), &mut stored);
    assert!(!stored.is_empty());
    for path in stored {
        let bytes = std::fs::read(&path).unwrap();
        for marker in MARKERS {
            let found = bytes.windows(marker.len()).any(|w| w == marker.as_bytes());
            assert!(!found, "{marker} is in {}", path.display());
        }
    }
}

/// US3.1 to US3.4: the calls and tokens of each tool, and the largest output with what it was
/// called on.
#[tokio::test(flavor = "multi_thread")]
async fn the_largest_output_and_tool() {
    let turns = Turns3::new();
    let (stand, office) = Stand::with_office_scripted(&turns.script()).await;
    let (worker, task) = stand.briefed(&office).await;
    view_of(&stand, &task, PLAN).await;
    // A later request carries the outputs.
    to_implementation(&stand, &office, &worker).await;
    let view = view_of(&stand, &task, PLAN + IMPLEMENTATION).await;

    let tools = view["tools"].as_array().unwrap();
    assert_eq!(tools[0]["tool"], "Read", "{view}");
    assert_eq!(
        (&tools[0]["calls"], &tools[0]["failed"]),
        (&json!(1), &json!(0))
    );
    let number = |v: &Value| v.as_u64().unwrap_or_else(|| panic!("{view}"));
    let (added, carried) = (number(&tools[0]["added"]), number(&tools[0]["carried"]));
    assert!(added > 5_000, "{view}");
    assert_eq!(number(&tools[0]["sum"]), added + carried);
    assert_eq!(row(&view, "tools", "tool", "Bash")["calls"], 1);

    let largest = &view["outputs"][0];
    assert_eq!(largest["tool"], "Read", "{view}");
    assert_eq!(largest["label"], "big.txt", "{view}");
    assert_eq!(number(&largest["tokens"]), added);
    assert_eq!(number(&largest["requests"]), 1, "one request carried it");
    assert_eq!(number(&largest["carried"]), added);
    assert_eq!(view["micold_tool_outputs"], 0);
}

/// SC-002: the orchestrator stops in the middle of a turn, the turn goes on in the pod, and after
/// the link is back nothing is missing and nothing counts twice.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_cut_in_a_turn_loses_and_repeats_nothing() {
    let turns = Turns3::new();
    let gate = turns.file("go");
    let halves = second_turn();
    let write = |name: &str, lines: &[Value]| {
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        std::fs::write(turns.dir.path().join(name), text).unwrap();
    };
    write("t2a", &halves[..2]);
    write("t2b", &halves[2..]);
    let script = format!(
        "turn {}\nturn {}\nawait-file {gate}\ntranscript {}\n",
        turns.file("t1"),
        turns.file("t2a"),
        turns.file("t2b"),
    );
    let (stand, office) = Stand::with_office_scripted(&script).await;
    let (worker, task) = stand.briefed(&office).await;
    view_of(&stand, &task, PLAN).await;
    to_implementation(&stand, &office, &worker).await;
    until("the turn runs", async || stand.in_turn(&worker)).await;

    let clock = Arc::clone(&stand.clock);
    let (dir, listener, templates) = stand.stop().await;
    std::fs::write(&gate, "").unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    let stand = Stand::on_clock(dir, listener, templates, None, clock).await;

    view_of(&stand, &task, PLAN + IMPLEMENTATION).await;
    // What would come twice comes with the next looks.
    tokio::time::sleep(TOKEN_USE_LOOK + Duration::from_secs(2)).await;
    let mut ws = stand.api.client().await;
    let view = token_use(&mut ws, "task", &task).await;
    assert_eq!(view["total"]["total"], PLAN + IMPLEMENTATION, "{view}");
}

/// FR-003: removing a daemon in the middle of a turn stops its session first, so the request the
/// turn holds back until it ends is handed over before the instance goes.
#[tokio::test(flavor = "multi_thread")]
async fn removing_a_daemon_in_a_turn_keeps_that_turns_request() {
    let turns = Turns3::new();
    let open: String = second_turn()[..2]
        .iter()
        .map(|line| format!("{line}\n"))
        .collect();
    std::fs::write(turns.dir.path().join("t2a"), open).unwrap();
    let script = format!(
        "turn {}\nturn {}\nawait-file {}\n",
        turns.file("t1"),
        turns.file("t2a"),
        turns.file("never"),
    );
    let (stand, office) = Stand::with_office_scripted(&script).await;
    let (worker, task) = stand.briefed(&office).await;
    view_of(&stand, &task, PLAN).await;
    to_implementation(&stand, &office, &worker).await;
    until("the turn runs", async || stand.in_turn(&worker)).await;
    tokio::time::sleep(TOKEN_USE_LOOK + Duration::from_secs(2)).await;
    let mut ws = stand.api.client().await;
    let held = token_use(&mut ws, "task", &task).await;
    assert_eq!(held["total"]["total"], PLAN, "{held}");

    // A daemon that is a worker's goes with its worker; one left without goes as any other (FR-021).
    run_sql(stand.dir(), "DELETE FROM worker_pods").await;
    let daemon = worker.instance.clone().unwrap();
    let remove = json!({"id":2,"type":"remove_provisioned_daemon","daemon":daemon,"confirm":true});
    let removed = ws.ask(remove).await;
    assert_eq!(removed["type"], "removed", "{removed}");
    view_of(&stand, &task, PLAN + IMPLEMENTATION).await;
}

/// (a) to (c) of plan.md M1 read on the page in Chromium, after the release and the restart. It
/// needs a browser and the web export `apps/client/dist-e2e`, so `mise run client-e2e-real` runs it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn token_use_in_the_browser() {
    let turns = Turns3::new();
    let (stand, task, view) = released_and_restarted(&turns).await;
    let mut browser = stand.browser("token-use");
    browser
        .env("MICOLD_E2E_TASK", &task)
        .env("MICOLD_E2E_VIEW", view.to_string());
    let ran = browser.status().await.expect("npx runs");
    assert!(ran.success(), "the browser's part failed: {ran}");
}
