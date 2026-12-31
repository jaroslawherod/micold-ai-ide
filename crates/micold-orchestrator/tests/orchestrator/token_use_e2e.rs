//! #3141 end to end (T046): a real orchestrator, the worker's real daemon and its collector over
//! their real link, and a stand-in `claude` that writes the transcript of each turn.
//!
//! The stand-in answers three turns: the brief (the plan), the answer to a question (the
//! implementation) and the message that brings a failed check back (the CI fixes).

use std::path::Path;

use super::coordinator_wake::HALF_AN_HOUR_AGO;
use super::*;
use crate::ws_support::Ws;
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::fleet::record::TenantId;
use micold_core::sessions::token_use::day::{Cell, CellUse, DayUse};
use micold_core::sessions::token_use::{Kinds, Owner, Part, PartKind, Rule, Saving, Source, Thing};
use micold_daemon::coordination::state_area::StateArea;
use micold_orchestrator::coordination::messages_store::SqlMessageStore;

const DAY_MS: i64 = 86_400_000;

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
        "message": {"id": format!("{id}___SESSION__"), "model": "claude-sonnet-5", "role": "assistant", "content": content,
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

/// Every `id` in what `read_inbox` answered.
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

/// The worker reads and acknowledges its inbox, so that the next message is told to it.
async fn reads_inbox(stand: &Stand, worker: &WorkerRecord) {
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

/// A task's worker plans, implements, has a failed check, fixes it and is merged: the task and
/// its figures.
async fn merged(stand: &Stand, office: &Office) -> (String, Value) {
    let (worker, task) = stand.briefed(office).await;
    view_of(stand, &task, PLAN).await;

    to_implementation(stand, office, &worker).await;
    view_of(stand, &task, PLAN + IMPLEMENTATION).await;
    reads_inbox(stand, &worker).await;

    commit(stand, &worker, "one");
    let red = json!({"checks": [{"name": "test", "conclusion": "FAILURE"}]});
    stand.reports(&worker, 7, red).await;
    let total = PLAN + IMPLEMENTATION + CI_FIXES;
    view_of(stand, &task, total).await;

    commit(stand, &worker, "two");
    let green = json!({"checks": [{"name": "test", "conclusion": "SUCCESS"}]});
    stand.reports(&worker, 7, green).await;
    stand.is_merged(office, &worker, 7).await;

    let view = view_of(stand, &task, total).await;
    assert_eq!(sum(&view["parts"]), total, "{view}");
    assert_eq!(sum(&view["rows"]), total, "{view}");
    assert_eq!(view["rows"].as_array().unwrap().len(), 1, "{view}");
    let of = |part| row(&view, "parts", "part", part)["figures"]["total"].clone();
    assert_eq!(of("plan"), PLAN);
    assert_eq!(of("implementation"), IMPLEMENTATION);
    assert_eq!(of("ci_fixes"), CI_FIXES);
    assert_eq!(row(&view, "parts", "part", "ci_fixes")["round"], 1);
    assert_eq!(view["incomplete"], json!([]), "{view}");
    (task, view)
}

/// The run of US1: plan, implementation, a failed check, fix, merge, the worker's release and a
/// restart. The task's figures, the same before and after it.
async fn released_and_restarted(turns: &Turns3) -> (Stand, String, Value) {
    let (stand, office) = Stand::with_office_scripted(&turns.script()).await;
    let (task, view) = merged(&stand, &office).await;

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

/// What one plain turn of the coordinator's stand-in uses.
const TURN: [u64; 4] = [10, 100, 1_000, 20];
const PLAIN: u64 = 10 + 100 + 1_000 + 20;
/// The first turn of a coordinator's session reads a long file: two requests.
const READING: u64 = (10 + 100 + 20) + (10 + 8_000 + 1_100 + 20);

/// The first turn of a coordinator's session: an instruction file of its state area, Micold's
/// tools, its inbox and a long file.
fn coordinator_first_turn() -> Vec<Value> {
    let file = format!("zz-secret-file {}", "x".repeat(40_000));
    let tools = json!([
        {"name": "mcp__micold__read_inbox", "description": "d".repeat(600)},
        {"name": "Read", "description": "d".repeat(600)},
    ]);
    vec![
        user("u1", json!("__MESSAGE__")),
        attachment(
            "a1",
            json!({"type": "instructions", "files": [{"path": "__CWD__/CLAUDE.md",
                "type": "Project", "content": "c".repeat(3_000)}]}),
        ),
        assistant(
            "msg_1a",
            json!([
                {"type": "tool_use", "id": "toolu_inbox", "name": "mcp__micold__read_inbox",
                    "input": {}},
                {"type": "tool_use", "id": "toolu_long", "name": "Read",
                    "input": {"file_path": "__CWD__/memory.md"}},
            ]),
            [10, 100, 0, 20],
        ),
        attachment("a3", json!({"type": "prompt_snapshot", "tools": tools})),
        user(
            "u2",
            json!([{"type": "tool_result", "tool_use_id": "toolu_inbox",
                "content": "i".repeat(2_000)}]),
        ),
        user(
            "u3",
            json!([{"type": "tool_result", "tool_use_id": "toolu_long", "content": file}]),
        ),
        assistant(
            "msg_1b",
            json!([{"type": "text", "text": "read"}]),
            [10, 8_000, 1_100, 20],
        ),
        result([20, 8_100, 1_100, 40]),
    ]
}

/// The stand-in's script for one coordinator session: its first turn, then `more` plain turns.
fn coordinator_script(turns: &Turns3, name: &str, more: u64) -> String {
    let mut sum = [20, 8_100, 1_100, 40];
    let mut files = vec![(format!("{name}1"), coordinator_first_turn())];
    for n in 2..2 + more {
        for (sum, used) in sum.iter_mut().zip(TURN) {
            *sum += used;
        }
        let lines = vec![
            user(&format!("u{n}0"), json!("__MESSAGE__")),
            assistant(
                &format!("msg_{n}"),
                json!([{"type": "text", "text": "noted"}]),
                TURN,
            ),
            result(sum),
        ];
        files.push((format!("{name}{n}"), lines));
    }
    let mut script = String::new();
    for (name, lines) in files {
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        std::fs::write(turns.dir.path().join(&name), text).unwrap();
        script.push_str(&format!("turn {}\n", turns.file(&name)));
    }
    script
}

/// The state area of `office`'s coordinator, where its CLI runs.
fn area_of(stand: &Stand, office: &Office) -> std::path::PathBuf {
    let home = stand.listener.home(&office.daemon).unwrap();
    StateArea::at(&home.join("data"), &office.coordinator)
        .unwrap()
        .worktree()
}

/// The coordinator's session is ended, and its next one does `script`: that session's office.
async fn next_session(stand: &Stand, office: &Office, script: &str) -> Office {
    let area = area_of(stand, office);
    until("the coordinator's CLI runs", async || {
        area.join("pid-record").exists()
    })
    .await;
    std::fs::write(area.join(".fake-stream"), script).unwrap();
    let mut ws = stand.api.client().await;
    let said = ws
        .ask(
            json!({"id": 1, "type": "end_session", "daemon": office.daemon,
            "session": office.session}),
        )
        .await;
    assert_eq!(said["type"], "ok", "{said}");
    let mut new = None;
    within("the coordinator has a new session", async {
        loop {
            let found = stand.office(&office.coordinator).await;
            if found.session != office.session {
                new = Some(found);
                return;
            }
            tokio::time::sleep(LOOK).await;
        }
    })
    .await;
    new.unwrap()
}

/// The total of session `id` once it is `at_least`.
async fn session_total(stand: &Stand, id: &str, at_least: u64) -> u64 {
    let mut ws = stand.api.client().await;
    let mut total = 0;
    within(&format!("{at_least} tokens of {id}"), async {
        loop {
            let asked = json!({"id": 1, "type": "get_token_use",
                "subject": {"kind": "session", "id": id}, "period": "all"});
            total = ws.ask(asked).await["view"]["total"]["total"]
                .as_u64()
                .unwrap_or_default();
            if total >= at_least {
                return;
            }
            tokio::time::sleep(LOOK * 25).await;
        }
    })
    .await;
    total
}

/// The coordinator reads and acknowledges its inbox. A message acknowledged in the second a turn
/// starts still counts as waiting then, so the next one comes a second later.
async fn coordinator_reads_inbox(stand: &Stand, office: &Office) {
    let inbox = stand.call(office, "read_inbox", json!({})).await.unwrap();
    let mut found = Vec::new();
    ids(&inbox, &mut found);
    stand
        .call(office, "read_inbox", json!({ "ack": found }))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(1_200)).await;
}

/// `event` waits in the coordinator's inbox, and `ago` makes it due (#3230): the test waits neither a
/// minute nor half an hour.
async fn due(stand: &Stand, office: &Office, event: CoordinatorEvent, ago: &'static str) {
    until(event.as_str(), async || {
        let id = office.coordinator.clone();
        read(stand.dir(), move |db| {
            let all = SqlMessageStore::new(db, TenantId::default()).list(&id);
            let mut all = all.unwrap().into_iter();
            all.any(|(m, _)| m.message.event_type.as_deref() == Some(event.as_str()))
        })
        .await
    })
    .await;
    stand.sql(ago).await;
}

/// The user writes to the coordinator.
async fn user_writes(stand: &Stand, daemon: &str, session: &str, text: &str) {
    let mut ws = stand.api.client().await;
    let said = ws
        .ask(json!({"id": 1, "type": "send_prompt", "daemon": daemon,
            "session": session, "text": text}))
        .await;
    assert_eq!(said["type"], "ok", "{said}");
}

/// US4.1 to US4.4 and US4.7: a coordinator's total over a replaced session, what woke it, whose
/// text fills it, its tool outputs and what its tasks cost stand after a restart.
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_parts_sources_and_outputs() {
    let turns = Turns3::new();
    let (stand, office) = Stand::with_office_scripted(&turns.script()).await;

    // Its first session: the briefing and a message of the user.
    let script = coordinator_script(&turns, "a", 1);
    let first = next_session(&stand, &office, &script).await;
    session_total(&stand, &first.session, READING).await;
    user_writes(&stand, &first.daemon, &first.session, "How far is it?").await;
    session_total(&stand, &first.session, READING + PLAIN).await;

    // It is replaced; its next one hands out a task and is woken by its worker.
    let script = coordinator_script(&turns, "b", 8);
    let office = next_session(&stand, &first, &script).await;
    let mut total = session_total(&stand, &office.session, READING).await;
    coordinator_reads_inbox(&stand, &office).await;

    let (worker, task) = stand.briefed(&office).await;
    view_of(&stand, &task, PLAN).await;
    // It is told that the worker started.
    let started = CoordinatorEvent::WorkerStarted;
    due(&stand, &office, started, HALF_AN_HOUR_AGO).await;
    total = session_total(&stand, &office.session, total + PLAIN).await;
    coordinator_reads_inbox(&stand, &office).await;
    let says =
        async |tool: &str, args: Value| stand.worker_says(&worker, tool, args).await.unwrap();
    says("record_plan", json!({"plan": "do it"})).await;
    says(
        "ask_coordinator",
        json!({"subject": "Which port?", "request_id": "q1"}),
    )
    .await;
    total = session_total(&stand, &office.session, total + PLAIN).await;
    coordinator_reads_inbox(&stand, &office).await;
    stand
        .call(
            &office,
            "answer_question",
            json!({"request_id": "q1", "text": "Port 80."}),
        )
        .await
        .unwrap();
    view_of(&stand, &task, PLAN + IMPLEMENTATION).await;
    reads_inbox(&stand, &worker).await;

    commit(&stand, &worker, "one");
    let red = json!({"checks": [{"name": "test", "conclusion": "FAILURE"}]});
    stand.reports(&worker, 7, red).await;
    due(&stand, &office, CoordinatorEvent::CiFailed, A_MINUTE_AGO).await;
    total = session_total(&stand, &office.session, total + PLAIN).await;
    coordinator_reads_inbox(&stand, &office).await;

    commit(&stand, &worker, "two");
    let green = json!({"checks": [{"name": "test", "conclusion": "SUCCESS"}]});
    stand.reports(&worker, 7, green).await;
    let done = json!({"outcome": "succeeded", "prs": [{"number": 7}]});
    says("report_done", done).await;
    total = session_total(&stand, &office.session, total + PLAIN).await;
    let second = total;
    let of_task = view_of(&stand, &task, PLAN + IMPLEMENTATION + CI_FIXES).await;

    let stand = stand.restart().await;
    let mut ws = stand.api.client().await;
    let view = token_use(&mut ws, "coordinator", &office.coordinator).await;
    // US4.1: one total over both sessions, each listed with its own.
    let own = |view: &Value, id: &str| row(view, "rows", "id", id)["figures"]["total"].clone();
    assert_eq!(own(&view, &first.session), READING + PLAIN, "{view}");
    assert!(
        own(&view, &office.session).as_u64().unwrap() >= second,
        "{view}"
    );
    let total = view["total"]["total"].as_u64().unwrap();
    assert_eq!(
        total,
        READING + PLAIN + own(&view, &office.session).as_u64().unwrap()
    );
    for kind in ["input", "written", "read", "output", "weighted"] {
        assert!(view["total"][kind].as_u64().unwrap() > 0, "{kind}: {view}");
    }
    // US4.2: each cause with its turns, and the parts add up.
    for (part, turns) in [
        ("start", 2),
        ("user", 1),
        ("worker_questions", 1),
        ("returned_work", 1),
        ("worker_reports", 1),
        ("other_events", 1),
    ] {
        let found = row(&view, "parts", "part", part);
        assert!(found["turns"].as_u64().unwrap() >= turns, "{part}: {view}");
        assert!(found["figures"]["total"].as_u64().unwrap() > 0, "{view}");
    }
    assert_eq!(row(&view, "parts", "part", "start")["turns"], 2);
    assert_eq!(row(&view, "parts", "part", "user")["turns"], 1);
    assert_eq!(sum(&view["parts"]), total, "{view}");
    // US4.3: whose text.
    assert_eq!(sum(&view["sources"]), total, "{view}");
    let micold = items(&view, "micold");
    for part in ["role_prompt", "tool", "runtime_messages"] {
        assert!(micold.contains(&part), "{part}: {view}");
    }
    assert!(items(&view, "harness").contains(&"instructions"), "{view}");
    // US4.4: each tool, Micold's own included, and the largest outputs.
    for tool in ["mcp__micold__read_inbox", "Read"] {
        let found = row(&view, "tools", "tool", tool);
        assert!(found["calls"].as_u64().unwrap() >= 2, "{view}");
        assert!(found["sum"].as_u64().unwrap() > 0, "{view}");
    }
    assert_eq!(view["outputs"][0]["tool"], "Read", "{view}");
    assert!(view["micold_tool_outputs"].as_u64().unwrap() > 0, "{view}");
    // US4.7: the tasks it handed out stand beside, not in the total.
    assert_eq!(view["beside"]["total"], of_task["total"]["total"], "{view}");
    assert_eq!(
        row(&view, "rows", "id", &task)["figures"]["total"],
        of_task["total"]["total"]
    );
}

/// US5.1, US5.2 and US5.4: a project is the sum of its tasks and of its sessions without a task;
/// its coordinator's tokens stand beside it.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_is_the_sum_of_its_rows() {
    let turns = Turns3::new();
    let (stand, office) = Stand::with_office_scripted(&turns.script()).await;
    let script = coordinator_script(&turns, "a", 4);
    let office = next_session(&stand, &office, &script).await;
    session_total(&stand, &office.session, READING).await;

    let (_, task) = stand.briefed(&office).await;
    view_of(&stand, &task, PLAN).await;
    let args = json!({"project": A, "branch": "feat/loose"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    stand
        .until_row("the second worker runs", |w| {
            w.task.is_none() && w.state == WorkerState::Running && w.briefed
        })
        .await;
    let workers = stand.workers().await;
    let loose = workers.iter().find(|w| w.task.is_none()).unwrap();
    let daemon = loose.instance.clone().unwrap();
    let loose = stand.session(loose).await;
    user_writes(&stand, &daemon, &loose, "Look around.").await;
    session_total(&stand, &loose, PLAN).await;

    let stand = stand.restart().await;
    let mut ws = stand.api.client().await;
    let coordinator = token_use(&mut ws, "coordinator", &office.coordinator).await;
    let view = token_use(&mut ws, "project", A).await;
    let total = view["total"]["total"].as_u64().unwrap();
    assert_eq!(total, 2 * PLAN, "{view}");
    assert_eq!(sum(&view["rows"]), total, "{view}");
    assert_eq!(sum(&view["parts"]), total, "{view}");
    assert_eq!(sum(&view["sources"]), total, "{view}");
    assert_eq!(row(&view, "rows", "id", &task)["kind"], "task");
    assert_eq!(row(&view, "rows", "id", &loose)["kind"], "session");
    assert_eq!(
        row(&view, "parts", "part", "plan")["figures"]["total"],
        PLAN
    );
    assert_eq!(view["beside"]["total"], coordinator["total"]["total"]);
    assert_eq!(view["coordinators"][0]["id"], office.coordinator.as_str());
}

/// The suggestions of a view as `(rule, key, owner)`.
fn suggested<'a>(view: &'a Value) -> Vec<(&'a str, &'a str, &'a str)> {
    let rows = view["suggestions"].as_array();
    let rows = rows.unwrap_or_else(|| panic!("no suggestions: {view}"));
    let text = |row: &'a Value, key: &str| row[key].as_str().unwrap_or_default();
    rows.iter()
        .map(|r| (text(r, "rule"), text(r, "key"), text(r, "owner")))
        .collect()
}

/// A coordinator's session of one turn with a short output.
fn quiet_script(turns: &Turns3) -> String {
    let lines = [
        user("q1", json!("__MESSAGE__")),
        assistant(
            "msg_q1",
            json!([{"type": "tool_use", "id": "toolu_q", "name": "Read",
                "input": {"file_path": "__CWD__/note.md"}}]),
            TURN,
        ),
        user(
            "q2",
            json!([{"type": "tool_result", "tool_use_id": "toolu_q", "content": "short"}]),
        ),
        assistant("msg_q2", json!([{"type": "text", "text": "noted"}]), TURN),
        result(TURN.map(|n| 2 * n)),
    ];
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(turns.dir.path().join("quiet"), text).unwrap();
    format!("turn {}\n", turns.file("quiet"))
}

/// US7.1, US7.2 and US4.6: an output over the bound has one suggestion with its tool, owner and
/// saving; a session with short outputs has none; a coordinator has its own.
#[tokio::test(flavor = "multi_thread")]
async fn an_oversized_output_is_suggested_once() {
    let turns = Turns3::new();
    let (stand, office) = Stand::with_office_scripted(&turns.script()).await;
    let quiet = next_session(&stand, &office, &quiet_script(&turns)).await;
    session_total(&stand, &quiet.session, 2 * PLAIN).await;
    let mut ws = stand.api.client().await;
    let view = token_use(&mut ws, "session", &quiet.session).await;
    assert_eq!(suggested(&view), [], "{view}");

    let script = coordinator_script(&turns, "a", 4);
    let office = next_session(&stand, &quiet, &script).await;
    session_total(&stand, &office.session, READING).await;
    let view = token_use(&mut ws, "coordinator", &office.coordinator).await;
    let oversized = ("oversized_output", "Read", "coordinator");
    assert_eq!(suggested(&view), [oversized], "{view}");

    let (worker, task) = stand.briefed(&office).await;
    view_of(&stand, &task, PLAN).await;
    to_implementation(&stand, &office, &worker).await;
    let view = view_of(&stand, &task, PLAN + IMPLEMENTATION).await;
    let oversized = ("oversized_output", "Read", "project");
    assert_eq!(suggested(&view), [oversized], "{view}");
    let found = &view["suggestions"][0];
    assert_eq!(found["evidence"]["label"], "big.txt", "{view}");
    assert!(found["tokens"].as_u64().unwrap() > 6_000, "{view}");
    assert!(found["weighted"].as_u64().unwrap() > 6_000, "{view}");
    assert_eq!(found["cases"], 1, "{view}");
    let view = token_use(&mut ws, "project", A).await;
    assert_eq!(suggested(&view), [oversized], "{view}");
    assert_eq!(view["suggestions"][0]["tasks"], 1, "{view}");
}

/// The statements that record session `id` with `days`, for a task of [`A`] (`Some`) or for
/// coordinator `of`.
fn recorded(id: &str, task: Option<&str>, of: &str, days: &[(i64, DayUse)]) -> String {
    let (project, coordinator, task) = match task {
        Some(task) => (format!("'{A}'"), "NULL".to_owned(), format!("'{task}'")),
        None => ("NULL".to_owned(), format!("'{of}'"), "NULL".to_owned()),
    };
    let at = days[0].0 * DAY_MS;
    let mut sql = format!(
        "INSERT INTO token_use_sessions (tenant_id, session_id, daemon_id, project, \
         coordinator_id, task_id, first_at, last_at) \
         VALUES ('default','{id}','d-old',{project},{coordinator},{task},{at},{at});"
    );
    for (day, body) in days {
        let body = body.to_json().unwrap().replace('\'', "''");
        sql.push_str(&format!(
            "INSERT INTO token_use_days (tenant_id, session_id, day, body) \
             VALUES ('default','{id}',{day},'{body}');"
        ));
    }
    sql
}

/// A day with `turns` turns, requests of `total` tokens and, unless `saving` is 0, an oversized
/// output of `Read` that would have saved `saving` weighted tokens.
fn a_day(turns: u64, total: u64, saving: u64) -> DayUse {
    let mut day = DayUse::default();
    let cell = Cell {
        part: Part::Implementation,
        model: "claude-sonnet-5".into(),
        effort: None,
    };
    let kinds = Kinds {
        input: total,
        ..Kinds::default()
    };
    day.parts.insert(cell, CellUse { kinds, requests: 1 });
    day.turns.insert(Part::Implementation, turns);
    if saving > 0 {
        day.add_saving(&Saving {
            rule: Rule::OversizedOutput,
            key: "Read".into(),
            owner: Owner::new(Source::ClaudeCode, PartKind::Tool, Thing::Tool, "Read"),
            id: "toolu_old".into(),
            began_at: 0,
            cases: 1,
            tokens: saving,
            weighted: saving * 1_000,
        });
    }
    day
}

/// The statements that add an ended task of [`A`] that started on `day`, with its session.
fn ended_task(n: u64, of: &str, day: i64, total: u64, saving: u64) -> String {
    let (id, started) = (format!("old-{n}"), day * 86_400 + 60);
    let task = format!(
        "INSERT INTO queue_tasks (tenant_id, id, coordinator_id, project, title, brief, \
         position, state, version, created_at, updated_at, phase, started_at) \
         VALUES ('default','{id}','{of}','{A}','{id}','',{n},'done',1,{started},{started},\
         'done',{started});"
    );
    let session = format!("s-{id}");
    task + &recorded(&session, Some(&id), of, &[(day, a_day(1, total, saving))])
}

/// US8.1 and US8.3: a suggestion marked done shows the medians before and after its day, for a
/// project over its tasks and for a coordinator over its days, also after a restart.
#[tokio::test(flavor = "multi_thread")]
async fn a_done_suggestion_shows_before_and_after() {
    let turns = Turns3::new();
    let (stand, office) = Stand::with_office_scripted(&turns.script()).await;
    let script = coordinator_script(&turns, "a", 8);
    let office = next_session(&stand, &office, &script).await;
    session_total(&stand, &office.session, READING).await;
    coordinator_reads_inbox(&stand, &office).await;
    let (task, _) = merged(&stand, &office).await;

    let today = i64::try_from(stand.clock.wall()).unwrap() / 86_400;
    let of = office.coordinator.as_str();
    // Merged, it is in HANDOFF, and one of today's medians once it is Done.
    let mut sql =
        format!("UPDATE queue_tasks SET phase = 'done', state = 'done' WHERE id = '{task}';");
    for (n, ago, total, saving) in [
        (1, 2, 10_000, 4_000),
        (2, 1, 20_000, 5_000),
        (3, 1, 30_000, 6_000),
        (4, 0, 1_000, 0),
        (5, 0, 2_000, 0),
    ] {
        sql += &ended_task(n, of, today - ago, total, saving);
    }
    let days: Vec<(i64, DayUse)> = [
        (7, a_day(1, 10_000, 4_000)),
        (6, a_day(2, 40_000, 10_000)),
        (5, a_day(1, 30_000, 6_000)),
        (3, a_day(1, 100, 0)),
        (2, a_day(1, 200, 0)),
        (1, a_day(1, 300, 0)),
    ]
    .into_iter()
    .map(|(ago, day)| (today - ago, day))
    .collect();
    sql += &recorded("s-old", None, of, &days);
    let stand = stand.restart_after(sql).await;

    let mut ws = stand.api.client().await;
    for (kind, id, day) in [("project", A, today), ("coordinator", of, today - 4)] {
        let mark = json!({"id": 2, "type": "mark_suggestion",
            "subject": {"kind": kind, "id": id}, "rule": "oversized_output", "key": "Read",
            "state": {"done": day}});
        let said = ws.ask(mark).await;
        assert_eq!(said["type"], "suggestion_marked", "{said}");
    }

    let stand = stand.restart().await;
    let mut ws = stand.api.client().await;
    let project = token_use(&mut ws, "project", A).await;
    assert_eq!(suggested(&project), [], "{project}");
    let done = &project["done"][0];
    assert_eq!(done["done_on"], today, "{project}");
    assert_eq!(done["still_occurs"], false, "{project}");
    assert_eq!(
        done["compare"],
        json!({"before": {"n": 3, "saving": 5_000, "total": 20_000, "weighted": 20_000},
            "after": {"n": 3, "saving": 0, "total": 2_000, "weighted": 2_000},
            "missing_before": 0, "missing_after": 0, "left_out": 0}),
        "{project}"
    );
    let coordinator = token_use(&mut ws, "coordinator", of).await;
    assert_eq!(suggested(&coordinator), [], "{coordinator}");
    let done = &coordinator["done"][0];
    assert_eq!(done["still_occurs"], true, "{coordinator}");
    assert_eq!(
        done["compare"],
        json!({"before": {"n": 3, "saving": 5_000, "total": 20_000, "weighted": 20_000},
            "after": {"n": 4, "saving": 0, "total": 250, "weighted": 250},
            "missing_before": 0, "missing_after": 0, "left_out": 0}),
        "{coordinator}"
    );
}

/// (a) to (c) of plan.md M1 read on the page in Chromium, after the release and the restart. It
/// needs a browser and the web export `apps/client/dist-e2e`, so `mise run client-e2e-real` runs it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn token_use_in_the_browser() {
    let turns = Turns3::new();
    let (stand, task, view) = released_and_restarted(&turns).await;
    let mut ws = stand.api.client().await;
    let project = token_use(&mut ws, "project", A).await;
    let oversized = ("oversized_output", "Read", "project");
    assert_eq!(suggested(&project), [oversized], "{project}");
    let mut browser = stand.browser("token-use");
    browser
        .env("MICOLD_E2E_TASK", &task)
        .env("MICOLD_E2E_VIEW", view.to_string())
        .env("MICOLD_E2E_PROJECT", A)
        .env("MICOLD_E2E_PROJECT_VIEW", project.to_string());
    let ran = browser.status().await.expect("npx runs");
    assert!(ran.success(), "the browser's part failed: {ran}");
}
