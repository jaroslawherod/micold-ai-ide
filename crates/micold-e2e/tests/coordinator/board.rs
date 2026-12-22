//! #2814 M1 (T002, K1, US1, US2, US5, US6): the kanban board on kind, over the client API and the
//! agent tools, with no browser. With PLAN 1 and IMPLEMENT 1 a second start is refused naming PLAN
//! `1/1`; a recorded plan is one comment on the issue in the fake GitHub and brings the item to
//! IMPLEMENT; a fast path item is refused for IMPLEMENT while PLAN is free; a raised limit reaches a
//! second client connection within 5 s and the start succeeds; a green pull request brings the item
//! to REVIEW/SHIP. No answer names a daemon.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use micold_e2e::cluster::{Cluster, PortForward};
use micold_e2e::env::cluster_or_skip;
use micold_e2e::mcp_tools::{binding_files_in, Tools};
use serde_json::{json, Value};

use crate::support::{
    claude_sessions_lock, container_of, map_project, ok, token_id, tools_in, Api, DAEMONS, IDENTITY,
};
use crate::tools::{assert_no_daemon_names, clone_on_both, end_workers, refusal, Running};

/// The fake GitHub repository behind `IDENTITY`.
const REPO: &str = "octo/repo";

/// The time a changed limit has to reach another open window (SC-006).
const LIMIT_REACHES_OTHERS: Duration = Duration::from_secs(5);

/// The binding files of every daemon's AI CLIs, with the container each is in.
fn bindings(cluster: &Cluster) -> BTreeSet<(String, String)> {
    DAEMONS
        .into_iter()
        .map(container_of)
        .flat_map(|container| {
            binding_files_in(cluster, &container)
                .into_iter()
                .map(move |file| (container.clone(), file))
        })
        .collect()
}

/// Starts `task` and returns its unit and its worker's tool server, on whichever daemon it landed.
fn start(
    cluster: &Cluster,
    api: &Api,
    coordinator: &Running<'_>,
    task: &str,
) -> (String, Tools, PortForward) {
    let before = bindings(cluster);
    let started = coordinator.tools.call("start_task", json!({"task": task}));
    assert_no_daemon_names("start_task", &started);
    let unit = started["unit"].as_str().expect("a unit").to_owned();
    let (container, file) = api.until(
        "the worker's MCP binding file",
        Duration::from_secs(60),
        || bindings(cluster).into_iter().find(|b| !before.contains(b)),
    );
    let (tools, forward) = tools_in(cluster, api, &container, &file);
    (unit, tools, forward)
}

/// Sets the project's limits through the client API.
fn set_limits(api: &Api, plan: u32, implement: u32) {
    let patched = ok(
        api.connect()
            .ask(json!({"type":"update_project","project":IDENTITY,
                "patch":{"kanban":{"limits":{"plan":plan,"implement":implement}}}}))
            .expect("update_project"),
        "update_project with kanban limits",
    );
    assert_eq!(patched["type"], "project_registry", "{patched}");
}

/// Puts the project's limits back to the defaults when the test ends, passed or not.
struct DefaultLimits<'a>(&'a Api);

impl Drop for DefaultLimits<'_> {
    fn drop(&mut self) {
        let reply = self
            .0
            .connect()
            .ask(json!({"type":"update_project","project":IDENTITY,"patch":{"kanban":{}}}));
        if !std::thread::panicking() {
            ok(reply.expect("update_project"), "the default limits");
        }
    }
}

fn enqueue(coordinator: &Running<'_>, title: &str, issue: u64) -> String {
    let made = coordinator.tools.call(
        "enqueue_task",
        json!({"project":"repo","title":title,"brief":"say hello","issue":{"number":issue}}),
    );
    assert_no_daemon_names("enqueue_task", &made);
    made["id"].as_str().expect("a task id").to_owned()
}

/// `task`'s row and the board of its project, as `list_queue` answers them.
fn board(coordinator: &Running<'_>, task: &str) -> (Value, Value) {
    let listed = coordinator.tools.call("list_queue", json!({}));
    assert_no_daemon_names("list_queue", &listed);
    let row = listed["tasks"]
        .as_array()
        .and_then(|rows| rows.iter().find(|t| t["id"] == json!(task)))
        .unwrap_or_else(|| panic!("{task} is not listed: {listed}"))
        .clone();
    (row, listed["boards"][0].clone())
}

/// The `n` and `limit` of `phase` on a board of `list_queue`.
fn occupancy(board: &Value, phase: &str) -> (Option<u64>, Option<u64>) {
    let phase = &board["phases"][phase];
    (phase["n"].as_u64(), phase["limit"].as_u64())
}

/// What `start_task` refused: `(phase, count, limit)` of the full phase.
fn full(refused: &Value) -> (String, u64, u64) {
    let (code, message) = refusal(refused);
    assert_eq!(code, "no_capacity", "{refused}");
    assert_no_daemon_names("start_task", refused);
    let full = &refused["structuredContent"]["error"]["full"];
    let phase = full["phase"]
        .as_str()
        .unwrap_or_else(|| panic!("a full phase, not the machine: {refused}"))
        .to_owned();
    let (count, limit) = (
        full["count"].as_u64().expect("a count"),
        full["limit"].as_u64().expect("a limit"),
    );
    assert!(message.contains(&format!("{count}/{limit}")), "{message}");
    (phase, count, limit)
}

fn wait_for_phase(api: &Api, coordinator: &Running<'_>, task: &str, phase: &str, within: u64) {
    api.until(
        &format!("{task} in {phase}"),
        Duration::from_secs(within),
        || (board(coordinator, task).0["phase"] == json!(phase)).then_some(()),
    );
}

/// The comments on issue `number` in the fake GitHub.
fn comments(api: &Api, number: u64) -> Vec<Value> {
    api.fake_control("/__comments", None)
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c["repo"] == json!(REPO) && c["number"] == json!(number))
        .collect()
}

#[test]
fn phases_limit_starts_and_a_plan_and_a_green_pull_request_move_an_item_on() {
    let Some(cluster) = cluster_or_skip("coordinator::board") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    clone_on_both(&api);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    // US6: the limits are the project's, set through the client API.
    let _defaults = DefaultLimits(&api);
    set_limits(&api, 1, 1);

    // A token the fake accepts, mapped to the project: the plan comment, the label and the pull
    // request are read and written with it.
    let mut ws = api.connect();
    let name = format!("board-{stamp}");
    ok(
        ws.ask(json!({"type":"add_github_token","name":name,
            "value":format!("fake-good-board-{stamp}"),"owner":"octo"}))
            .expect("add_github_token"),
        "add_github_token",
    );
    let listed = ok(
        ws.ask(json!({"type":"list_github_tokens"}))
            .expect("list_github_tokens"),
        "list_github_tokens",
    );
    map_project(&mut ws, IDENTITY, &token_id(&listed, &name));

    // Numbers no earlier run used on this fake.
    let first_issue = 100_000 + 10 * (stamp % 100_000);
    let (second_issue, fast_issue, pr) = (first_issue + 1, first_issue + 2, first_issue + 3);
    for (number, labels) in [
        (first_issue, json!([])),
        (second_issue, json!([])),
        (fast_issue, json!(["fast-path"])),
    ] {
        api.fake_control(
            "/__issue",
            Some(&json!({"repo": REPO, "number": number, "labels": labels})),
        );
    }

    let coordinator = Running::start(&cluster, &api, &format!("board-{stamp}"), &[IDENTITY]);
    let first = enqueue(&coordinator, "first", first_issue);
    let second = enqueue(&coordinator, "second", second_issue);
    let fast = enqueue(&coordinator, "fast", fast_issue);

    // US1: the second start is refused by the full phase's name, count and limit, and stays.
    let (unit, worker, _forward) = start(&cluster, &api, &coordinator, &first);
    assert_eq!(board(&coordinator, &first).0["phase"], "plan");
    let refused = coordinator
        .tools
        .result("start_task", json!({"task": second}));
    assert_eq!(full(&refused), ("plan".to_owned(), 1, 1), "{refused}");
    assert_eq!(board(&coordinator, &second).0["phase"], "todo");

    // US5: the recorded plan is one comment on the issue, and the item goes to IMPLEMENT.
    let plan = format!("Plan {stamp}: read the parser, then change it.");
    let recorded = worker.call("record_plan", json!({"plan": plan}));
    assert_no_daemon_names("record_plan", &recorded);
    wait_for_phase(&api, &coordinator, &first, "implement", 30);
    let posted = api.until("the plan's comment", Duration::from_secs(60), || {
        let posted = comments(&api, first_issue);
        (!posted.is_empty()).then_some(posted)
    });
    assert_eq!(posted.len(), 1, "one comment: {posted:?}");
    assert!(
        posted[0]["body"].as_str().unwrap().contains(&plan),
        "{posted:?}"
    );
    let (_, now) = board(&coordinator, &first);
    assert_eq!(occupancy(&now, "implement"), (Some(1), Some(1)), "{now}");
    assert_eq!(occupancy(&now, "plan"), (Some(0), Some(1)), "{now}");

    // US5: a fast path item skips PLAN, so IMPLEMENT refuses it although PLAN is free.
    let refused = coordinator
        .tools
        .result("start_task", json!({"task": fast}));
    assert_eq!(full(&refused), ("implement".to_owned(), 1, 1), "{refused}");

    // SC-006: the raised limit reaches a second client connection within 5 s.
    let mut other = api.connect();
    ok(
        other.ask(json!({"type":"subscribe"})).expect("subscribe"),
        "subscribe",
    );
    let raised = Instant::now();
    set_limits(&api, 1, 2);
    loop {
        let frame = other.read_text().expect("a change on the second client");
        let frame: Value = serde_json::from_str(&frame).expect("a JSON frame");
        let raised_to_two = frame["changes"].as_array().is_some_and(|changes| {
            changes.iter().any(|c| {
                c["entity"]["type"] == "project_board"
                    && c["entity"]["value"]["project"] == json!(IDENTITY)
                    && c["entity"]["value"]["limits"]["implement"] == json!(2)
            })
        });
        if raised_to_two {
            break;
        }
        assert!(raised.elapsed() < LIMIT_REACHES_OTHERS, "not seen in time");
    }
    assert!(raised.elapsed() < LIMIT_REACHES_OTHERS, "seen too late");
    let (_, now) = board(&coordinator, &first);
    assert_eq!(occupancy(&now, "implement"), (Some(1), Some(2)), "{now}");
    let (fast_unit, _, _) = start(&cluster, &api, &coordinator, &fast);
    let (row, _) = board(&coordinator, &fast);
    assert_eq!(row["phase"], "implement", "{row}");
    assert_eq!(row["fast_path"], true, "{row}");

    // US1: the reported pull request turns green and the item waits for the review.
    api.fake_control(
        "/__pr",
        Some(
            &json!({"repo": REPO, "number": pr, "state": "OPEN", "head": "h1",
            "checks": [{"name":"build","conclusion":"SUCCESS"}]}),
        ),
    );
    let reported = worker.call("report_pr", json!({"number": pr}));
    assert_no_daemon_names("report_pr", &reported);
    wait_for_phase(&api, &coordinator, &first, "review_ship", 60);

    end_workers(&coordinator, &[unit, fast_unit]);
}
