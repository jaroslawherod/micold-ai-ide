//! #2778 M5 (T057, US10, FR-060 to FR-069): a coordinator's task queue through its MCP tools on
//! kind. It enqueues in order with an edge; `start_task` starts a worker at most once, also for two
//! calls at once, and refuses by the queue's rules; the order is only a hint (a reorder starts
//! nothing); a task whose worker is stopped is BLOCKED where it is, and ends when its unit is closed:
//! the coordinator, refused for capacity before, gets one `capacity_free` (not doubled while
//! unacknowledged) naming the startable tasks and no daemon; a cancelled task blocks its dependent with an `item_blocked` event. The
//! gate-N and restart cases run on the SQL store in
//! `crates/micold-orchestrator/tests/orchestrator/queue.rs` and in the stack spec
//! `apps/client/e2e/stack/coordinator-queue.spec.ts` (gate of one worker). The cases below the first
//! test are the gate of N and the orchestrator restart (`harness.rs`).

use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::board::{board, full, occupancy, set_limits, DefaultLimits};
use crate::harness::{restart_orchestrator, GateOfOne};
use crate::rig::{assert_no_daemon_names, end_workers, ready_on_both, refusal, Running};
use crate::support::{claude_sessions_lock, Api, IDENTITY};

fn enqueue(coordinator: &Running<'_>, title: &str, after: Option<&str>) -> String {
    let mut args = json!({"project":"repo","title":title,"brief":"say hello"});
    if let Some(after) = after {
        args["after"] = json!(after);
    }
    let made = coordinator.tools.call("enqueue_task", args);
    assert_no_daemon_names("enqueue_task", &made);
    made["id"].as_str().expect("a task id").to_owned()
}

fn events(inbox: &Value, kind: &str) -> Vec<Value> {
    inbox["events"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.to_string().contains(kind))
        .collect()
}

/// `task`'s row in `list_queue`.
fn row(coordinator: &Running<'_>, task: &str) -> Value {
    let listed = coordinator.tools.call("list_queue", json!({}));
    listed["tasks"]
        .as_array()
        .and_then(|rows| rows.iter().find(|t| t["id"] == json!(task)))
        .cloned()
        .unwrap_or_else(|| panic!("{task} is not listed: {listed}"))
}

fn phase(coordinator: &Running<'_>, task: &str) -> String {
    row(coordinator, task)["phase"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn the_coordinator_starts_queued_tasks_and_hears_when_capacity_frees() {
    let Some(cluster) = cluster_or_skip("coordinator::queue") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    ready_on_both(&api);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let coordinator = Running::start(&cluster, &api, &format!("queue-{stamp}"), &[IDENTITY]);

    // FR-060: enqueue in order, with an edge; the listing is in position order, no daemon named.
    let a = enqueue(&coordinator, "alpha", None);
    let b = enqueue(&coordinator, "beta", Some(&a));
    let c = enqueue(&coordinator, "gamma", None);
    let listed = coordinator.tools.call("list_queue", json!({}));
    assert_no_daemon_names("list_queue", &listed);
    let order: Vec<&str> = listed["tasks"]
        .as_array()
        .expect("tasks")
        .iter()
        .filter_map(|t| t["id"].as_str())
        .collect();
    assert_eq!(order, [a.as_str(), b.as_str(), c.as_str()], "{listed}");
    let empty = coordinator.tools.result(
        "enqueue_task",
        json!({"project":"repo","title":"t","brief":"  "}),
    );
    assert_eq!(refusal(&empty).0, "empty_brief", "{empty}");
    let cycle = coordinator
        .tools
        .result("set_task_after", json!({"task":a,"after":b}));
    assert_eq!(refusal(&cycle).0, "dependency_cycle", "{cycle}");

    // FR-065: a reorder starts nothing.
    coordinator
        .tools
        .call("reorder_task", json!({"task":c,"position":0}));
    assert_eq!(phase(&coordinator, &c), "todo");

    // FR-062: each refusal of start_task.
    let unknown = coordinator
        .tools
        .result("start_task", json!({"task":"no-such-task"}));
    assert_eq!(refusal(&unknown).0, "unknown_task", "{unknown}");
    let waiting = coordinator.tools.result("start_task", json!({"task":b}));
    let (code, message) = refusal(&waiting);
    assert_eq!(code, "task_waiting", "{waiting}");
    assert!(
        message.contains(&a),
        "names the task it waits for: {message}"
    );

    // Started once; a second start is task_running.
    let started = coordinator.tools.call("start_task", json!({"task":a}));
    assert_no_daemon_names("start_task", &started);
    let unit = started["unit"].as_str().expect("a unit ref").to_owned();
    let again = coordinator.tools.result("start_task", json!({"task":a}));
    assert_eq!(refusal(&again).0, "task_running", "{again}");

    // Two calls at once: one starts the task, the other is refused (task_running, or no_capacity).
    let (one, two) = std::thread::scope(|s| {
        let first = s.spawn(|| coordinator.tools.result("start_task", json!({"task":c})));
        let second = s.spawn(|| coordinator.tools.result("start_task", json!({"task":c})));
        (first.join().unwrap(), second.join().unwrap())
    });
    let ok = [&one, &two]
        .iter()
        .filter(|r| r["isError"] != json!(true))
        .count();
    assert!(ok <= 1, "at most one start: {one} {two}");
    for r in [&one, &two] {
        if r["isError"] == json!(true) {
            let code = refusal(r).0;
            assert!(code == "task_running" || code == "no_capacity", "{r}");
        }
    }

    // #2814 FR-036: the worktree of `a` is deleted, so its worker is stopped: `a` keeps its phase and
    // is BLOCKED, and `b` (after it) still waits.
    let zeta = enqueue(&coordinator, "zeta", None);
    coordinator
        .tools
        .call("delete_worktree", json!({"ref":unit}));
    let stopped = row(&coordinator, &a);
    assert_eq!(stopped["phase"], "plan", "{stopped}");
    assert_eq!(stopped["blocks"], json!(["worker_stopped"]), "{stopped}");
    assert_eq!(row(&coordinator, &b)["blocks"], json!([]));

    // #2883: only a coordinator refused for capacity is told. PLAN's limit is what it holds now (`a`
    // keeps its place), so the start of `zeta` is refused until `a` ends.
    let (held, _) = occupancy(&board(&coordinator, &a).1, "plan");
    let held = held.expect("a count of PLAN");
    let _defaults = DefaultLimits(&api);
    set_limits(&api, u32::try_from(held).expect("a small count"), 2);
    let refused = coordinator.tools.result("start_task", json!({"task":zeta}));
    assert_eq!(full(&refused), ("plan".to_owned(), held, held), "{refused}");

    // FR-063, FR-066: the unit of `a` is closed; `a` ends and one capacity_free arrives, naming the
    // startable tasks and no daemon; nothing more while it is unacknowledged. `a` ends failed, so `b`
    // is blocked and `c` runs: `zeta` is the task left to start, since an event goes out only to a
    // coordinator refused for capacity with a startable task (FR-062). What was told before the close
    // is acknowledged.
    let inbox = coordinator.tools.call("read_inbox", json!({}));
    let seen: Vec<Value> = events(&inbox, "capacity_free");
    if !seen.is_empty() {
        let ids: Vec<Value> = seen.iter().map(|e| e["id"].clone()).collect();
        coordinator.tools.call("read_inbox", json!({"ack": ids}));
    }
    coordinator
        .tools
        .call("close_unit", json!({"session": stopped["unit"]}));
    let free = api.until(
        "a capacity_free event after the unit was closed",
        Duration::from_secs(30),
        || {
            let inbox = coordinator.tools.call("read_inbox", json!({}));
            let free = events(&inbox, "capacity_free");
            (!free.is_empty()).then_some(free)
        },
    );
    assert_eq!(free.len(), 1, "{free:?}");
    assert!(free[0].to_string().contains(&zeta), "names zeta: {free:?}");
    assert_no_daemon_names("capacity_free", &free[0]);
    assert_eq!(phase(&coordinator, &a), "failed");
    std::thread::sleep(Duration::from_secs(5));
    let inbox = coordinator.tools.call("read_inbox", json!({}));
    assert_eq!(
        events(&inbox, "capacity_free").len(),
        1,
        "not doubled: {inbox}"
    );

    // FR-061: a cancelled task blocks the task that waits for it, with an item_blocked event.
    let d = enqueue(&coordinator, "delta", None);
    let e = enqueue(&coordinator, "epsilon", Some(&d));
    coordinator.tools.call("cancel_task", json!({"task":d}));
    assert_eq!(row(&coordinator, &e)["blocks"], json!(["dependency"]));
    // The inbox also lists `beta`'s event, unacknowledged since `a` failed: wait for epsilon's.
    let blocked = api.until(
        "an item_blocked event naming epsilon",
        Duration::from_secs(30),
        || {
            let inbox = coordinator.tools.call("read_inbox", json!({}));
            let blocked = events(&inbox, "item_blocked");
            blocked
                .iter()
                .any(|ev| ev.to_string().contains(&e))
                .then_some(blocked)
        },
    );
    let naming = |task: &str| {
        blocked
            .iter()
            .filter(|ev| ev.to_string().contains(task))
            .count()
    };
    assert_eq!(naming(&e), 1, "one event for epsilon: {blocked:?}");
    assert_eq!(
        naming(&b),
        1,
        "one event for beta, after a failed: {blocked:?}"
    );
    let refused = coordinator.tools.result("start_task", json!({"task":e}));
    assert_eq!(refusal(&refused).0, "task_blocked", "{refused}");
    let started: Vec<String> = [&one, &two]
        .iter()
        .filter(|r| r["isError"] != json!(true))
        .filter_map(|r| r["structuredContent"]["unit"].as_str().map(str::to_owned))
        .collect();
    end_workers(&coordinator, &started);
}

fn stamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// The coordinator's queue as the client API lists it: `(id, phase)` in position order.
fn listed(api: &Api, coordinator: &str) -> Vec<(String, String)> {
    let reply = api
        .connect()
        .ask(json!({"type":"list_queue","coordinator":coordinator}))
        .expect("list_queue");
    assert_eq!(reply["type"], "queue", "{reply}");
    reply["tasks"]
        .as_array()
        .expect("tasks")
        .iter()
        .map(|t| {
            (
                t["id"].as_str().unwrap_or_default().to_owned(),
                t["phase"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

/// FR-062, FR-063: with a gate of one worker per daemon, `start_task` starts tasks until the gate
/// is full; the next is refused `no_capacity` (no daemon named) and stays in TODO.
#[test]
fn start_task_stops_at_the_gate_and_leaves_the_rest_queued() {
    let Some(cluster) = cluster_or_skip("coordinator::queue") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    let gate = GateOfOne::set(&api);
    ready_on_both(&api);
    let coordinator = Running::start(&cluster, &api, &format!("gate-{}", stamp()), &[IDENTITY]);

    let tasks: Vec<String> = (0..3)
        .map(|n| enqueue(&coordinator, &format!("gate-{n}"), None))
        .collect();
    let mut started = Vec::new();
    let mut refused = None;
    for task in &tasks {
        let result = coordinator.tools.result("start_task", json!({"task":task}));
        if result["isError"] == json!(true) {
            refused = Some((task.clone(), result));
            break;
        }
        started.push(
            result["structuredContent"]["unit"]
                .as_str()
                .expect("a unit")
                .to_owned(),
        );
    }
    let (left, result) = refused.expect("the gate refuses a start before the third task");
    assert!(
        (1..=2).contains(&started.len()),
        "one worker per daemon at most: {started:?}"
    );
    assert_eq!(refusal(&result).0, "no_capacity", "{result}");
    assert_no_daemon_names("start_task", &result);
    assert_eq!(phase(&coordinator, &left), "todo", "left in TODO");
    end_workers(&coordinator, &started);
    drop(coordinator);
    drop(gate);
}

/// FR-069: the orchestrator restarting keeps the queue in order and starts nothing.
#[test]
fn an_orchestrator_restart_keeps_the_queue_and_starts_nothing() {
    let Some(cluster) = cluster_or_skip("coordinator::queue") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    ready_on_both(&api);
    let coordinator = Running::start(&cluster, &api, &format!("boot-{}", stamp()), &[IDENTITY]);
    let a = enqueue(&coordinator, "first", None);
    let b = enqueue(&coordinator, "second", Some(&a));
    let c = enqueue(&coordinator, "third", None);
    let want = vec![
        (a.clone(), "todo".to_owned()),
        (b.clone(), "todo".to_owned()),
        (c.clone(), "todo".to_owned()),
    ];

    restart_orchestrator(&api);

    // The coordinator's tool server runs in the daemon, which the restart does not touch; its calls
    // are refused until the daemon's link is back.
    let api = Api::open(&cluster);
    let kept = api.until(
        "the queue to answer after the restart",
        Duration::from_secs(180),
        || {
            let reply = api
                .try_connect()
                .and_then(|mut ws| {
                    ws.ask(json!({"type":"list_queue","coordinator":coordinator.made.id}))
                        .ok()
                })
                .filter(|r| r["type"] == "queue")?;
            Some(reply)
        },
    );
    let rows: Vec<(String, String)> = kept["tasks"]
        .as_array()
        .expect("tasks")
        .iter()
        .map(|t| {
            (
                t["id"].as_str().unwrap_or_default().to_owned(),
                t["phase"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    assert_eq!(rows, want, "the queue is kept, in order");
    std::thread::sleep(Duration::from_secs(10));
    assert_eq!(listed(&api, &coordinator.made.id), want, "nothing started");
}
