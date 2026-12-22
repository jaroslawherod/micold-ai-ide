//! #2814 M1 (T002, K1, US1, US2, US5, US6): the kanban board on kind, over the client API and the
//! agent tools, with no browser. With PLAN 1 and IMPLEMENT 1 a second start is refused naming PLAN
//! `1/1`; a recorded plan is one comment on the issue in the fake GitHub and brings the item to
//! IMPLEMENT; a fast path item is refused for IMPLEMENT while PLAN is free; a raised limit reaches a
//! second client connection within 5 s and the start succeeds; a green pull request brings the item
//! to REVIEW/SHIP. No answer names a daemon.
//!
//! M2 (T026, K2, US3, US4): a reported pull request parks its worker, whose process ends while its
//! worktree stays; failed checks bring the item back with `1/3` and the failing check in the inbox of
//! the resumed worker's new process; a green dependent is paused in CI without a slot meanwhile; the
//! third time blocks the item with one question to the user, and the user's answer lets the worker go
//! on.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use micold_e2e::cluster::{Cluster, PortForward};
use micold_e2e::env::cluster_or_skip;
use micold_e2e::mcp_tools::{binding_files_in, in_container, Tools, EACH_SESSION_CLI};
use serde_json::{json, Value};

use crate::support::{
    claude_sessions_lock, container_of, map_project, ok, token_id, tools_in, Api, DAEMONS, IDENTITY,
};
use crate::tools::{assert_no_daemon_names, clone_on_both, end_workers, refusal, Running};

/// The fake GitHub repository behind `IDENTITY`.
const REPO: &str = "octo/repo";

/// The time a changed limit has to reach another open window (SC-006).
const LIMIT_REACHES_OTHERS: Duration = Duration::from_secs(5);

/// The time a worker has to be parked, and to be back after its checks failed (SC-003, SC-005).
const PARKED_OR_BACK_WITHIN: Duration = Duration::from_secs(60);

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
    let (tools, forward, _) = new_worker(cluster, api, &before);
    (unit, tools, forward)
}

/// The tool server of the AI CLI that runs now and did not in `before`, and its binding file.
fn new_worker(
    cluster: &Cluster,
    api: &Api,
    before: &BTreeSet<(String, String)>,
) -> (Tools, PortForward, (String, String)) {
    let binding = api.until(
        "the worker's MCP binding file",
        PARKED_OR_BACK_WITHIN,
        || bindings(cluster).into_iter().find(|b| !before.contains(b)),
    );
    let (tools, forward) = tools_in(cluster, api, &binding.0, &binding.1);
    (tools, forward, binding)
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

/// Sets what the fake GitHub answers for pull request `number`: head `head` with one check, which
/// still runs without a `conclusion`.
fn script_check(api: &Api, number: u64, head: &str, check: &str, conclusion: Option<&str>) {
    let status = conclusion.map_or("IN_PROGRESS", |_| "COMPLETED");
    api.fake_control(
        "/__pr",
        Some(
            &json!({"repo": REPO, "number": number, "state": "OPEN", "head": head,
            "checks": [{"name": check, "status": status, "conclusion": conclusion}]}),
        ),
    );
}

/// The directory the AI CLI with the binding file `binding` works in.
fn worktree_of(cluster: &Cluster, (container, file): &(String, String)) -> String {
    let script = format!(
        "{EACH_SESSION_CLI}if tr '\\0' '\\n' <$p/cmdline | grep -qx -e '{file}'; then \
            readlink $p/cwd; fi; fi; done"
    );
    let dir = in_container(cluster, container, &script);
    dir.lines()
        .next()
        .unwrap_or_else(|| panic!("no process has {file}"))
        .trim()
        .to_owned()
}

/// A token the fake accepts, mapped to the project.
fn map_token(api: &Api, name: &str) {
    let mut ws = api.connect();
    ok(
        ws.ask(json!({"type":"add_github_token","name":name,
            "value":format!("fake-good-{name}"),"owner":"octo"}))
            .expect("add_github_token"),
        "add_github_token",
    );
    let listed = ok(
        ws.ask(json!({"type":"list_github_tokens"}))
            .expect("list_github_tokens"),
        "list_github_tokens",
    );
    map_project(&mut ws, IDENTITY, &token_id(&listed, name));
}

fn stamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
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
    let stamp = stamp();

    // US6: the limits are the project's, set through the client API.
    let _defaults = DefaultLimits(&api);
    set_limits(&api, 1, 1);

    // A token the fake accepts, mapped to the project: the plan comment, the label and the pull
    // request are read and written with it.
    map_token(&api, &format!("board-{stamp}"));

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

/// Reports pull request `number` and waits until the worker's process is gone and its item is in CI.
fn report_and_park(
    cluster: &Cluster,
    api: &Api,
    coordinator: &Running<'_>,
    (task, number): (&str, u64),
    (tools, binding): (&Tools, &(String, String)),
) {
    let reported = Instant::now();
    tools.call("report_pr", json!({"number": number}));
    api.until("the worker's process ends", PARKED_OR_BACK_WITHIN, || {
        (!bindings(cluster).contains(binding)).then_some(())
    });
    // SC-005: how long it took is in the shard's log.
    println!("{task}: parked after {:?}", reported.elapsed());
    let (row, _) = board(coordinator, task);
    assert_eq!(row["phase"], "ci", "{row}");
}

/// Makes the checks of `head` fail and waits until `task` is back in IMPLEMENT with `bounces`.
fn fail_checks(
    api: &Api,
    coordinator: &Running<'_>,
    (task, number): (&str, u64),
    (head, check): (&str, &str),
    bounces: u64,
) {
    script_check(api, number, head, check, Some("FAILURE"));
    let failed = Instant::now();
    wait_for_phase(
        api,
        coordinator,
        task,
        "implement",
        PARKED_OR_BACK_WITHIN.as_secs(),
    );
    // SC-003: how long it took is in the shard's log.
    println!("{task}: back after {:?}", failed.elapsed());
    let (row, project) = board(coordinator, task);
    assert_eq!(row["bounces"], json!(bounces), "{row}");
    assert_eq!(project["rules"]["max_ci_bounces"], 3, "{project}");
}

/// The unread `returned` event that names `check`, read over the worker's own tools.
fn returned_naming(api: &Api, worker: &Tools, check: &str) {
    api.until(
        &format!("a returned event naming {check}"),
        Duration::from_secs(30),
        || {
            let inbox = worker.call("read_inbox", json!({}));
            assert_no_daemon_names("read_inbox", &inbox);
            let text = inbox.to_string();
            (text.contains("returned") && text.contains(check)).then_some(())
        },
    );
}

#[test]
fn failed_checks_resume_the_parked_worker_and_the_third_time_asks_the_user() {
    let Some(cluster) = cluster_or_skip("coordinator::board") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    clone_on_both(&api);
    let stamp = stamp();
    map_token(&api, &format!("loop-{stamp}"));
    // Both issues take the fast path: K1 covers PLAN.
    let issue = 200_000_000 + 10 * (stamp % 100_000);
    let (pr, dependent_pr) = (issue + 2, issue + 3);
    for number in [issue, issue + 1] {
        api.fake_control(
            "/__issue",
            Some(&json!({"repo": REPO, "number": number, "labels": ["fast-path"]})),
        );
    }
    let coordinator = Running::start(&cluster, &api, &format!("loop-{stamp}"), &[IDENTITY]);
    let item = enqueue(&coordinator, "item", issue);
    let made = coordinator.tools.call(
        "enqueue_task",
        json!({"project":"repo","title":"dependent","brief":"say hello","after":item,
            "issue":{"number":issue + 1}}),
    );
    let dependent = made["id"].as_str().expect("a task id").to_owned();

    // FR-030, FR-034: the reported pull request parks the worker; its worktree stays.
    let others = bindings(&cluster);
    let (unit, worker, _forward) = start(&cluster, &api, &coordinator, &item);
    let binding = bindings(&cluster)
        .into_iter()
        .find(|b| !others.contains(b))
        .expect("the worker's process");
    let worktree = worktree_of(&cluster, &binding);
    // `start_task` answers the unit's ref; its id, which a question names, is in the row.
    let unit_id = board(&coordinator, &item).0["unit"].clone();
    assert!(unit_id.is_string(), "{unit_id}");
    script_check(&api, pr, "h1", "build", None);
    report_and_park(
        &cluster,
        &api,
        &coordinator,
        (&item, pr),
        (&worker, &binding),
    );
    let there = format!("test -d '{worktree}' && echo yes");
    assert_eq!(
        in_container(&cluster, &binding.0, &there).trim(),
        "yes",
        "the worktree stays: {worktree}"
    );
    assert_eq!(
        bindings(&cluster),
        others,
        "no worker runs while its item is in CI"
    );

    // US4: the dependent starts once its dependency is in CI, and reports green.
    let (dependent_unit, second, _second_forward) = start(&cluster, &api, &coordinator, &dependent);
    let second_binding = bindings(&cluster)
        .into_iter()
        .find(|b| !others.contains(b))
        .expect("the dependent's process");
    script_check(&api, dependent_pr, "d1", "build", Some("SUCCESS"));
    report_and_park(
        &cluster,
        &api,
        &coordinator,
        (&dependent, dependent_pr),
        (&second, &second_binding),
    );

    // SC-003: failed checks bring the item back; the resumed worker reads what failed.
    fail_checks(&api, &coordinator, (&item, pr), ("h1", "unit-one"), 1);
    let (row, project) = board(&coordinator, &dependent);
    assert_eq!(row["phase"], "ci", "{row}");
    assert_eq!(row["holds_slot"], false, "{row}");
    assert_eq!(row["waiting"]["cause"], "dependency", "{row}");
    assert_eq!(occupancy(&project, "ci").0, Some(0), "{project}");
    let (worker, _forward, binding) = new_worker(&cluster, &api, &others);
    returned_naming(&api, &worker, "unit-one");

    // The second time it only comes back.
    script_check(&api, pr, "h2", "build", None);
    report_and_park(
        &cluster,
        &api,
        &coordinator,
        (&item, pr),
        (&worker, &binding),
    );
    fail_checks(&api, &coordinator, (&item, pr), ("h2", "unit-two"), 2);
    let (worker, _forward, binding) = new_worker(&cluster, &api, &others);
    returned_naming(&api, &worker, "unit-two");

    // FR-035: the third time blocks it: no process, and one question with the three failures.
    script_check(&api, pr, "h3", "build", None);
    report_and_park(
        &cluster,
        &api,
        &coordinator,
        (&item, pr),
        (&worker, &binding),
    );
    fail_checks(&api, &coordinator, (&item, pr), ("h3", "unit-three"), 3);
    assert_eq!(
        board(&coordinator, &item).0["blocks"],
        json!(["bounce_limit"])
    );
    let mut ws = api.connect();
    let mut asked = || -> Vec<Value> {
        let listed = ws.ask(json!({"type":"list_questions"}));
        ok(listed.expect("list_questions"), "list_questions")["questions"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|q| q["asker_unit"] == unit_id && q["status"] == "pending")
            .collect()
    };
    let questions = api.until("the question", Duration::from_secs(30), || {
        let questions = asked();
        (!questions.is_empty()).then_some(questions)
    });
    std::thread::sleep(Duration::from_secs(10));
    assert_eq!(asked().len(), 1, "one question");
    let question = &questions[0];
    assert_eq!(question["escalated"], true, "{question}");
    for check in ["unit-one", "unit-two", "unit-three"] {
        assert!(
            question["body"].as_str().unwrap().contains(check),
            "{question}"
        );
    }
    assert_eq!(bindings(&cluster), others, "no worker runs while it waits");
    let refused = coordinator.tools.result(
        "answer_question",
        json!({"request_id": question["request_id"], "text": "go on"}),
    );
    assert_eq!(refusal(&refused).0, "user_only", "{refused}");

    // The user's answer clears the mark and the count, and the worker goes on with it.
    ok(
        api.connect()
            .ask(
                json!({"type":"answer_question","request_id":question["request_id"],
                "text":"go on: pin the parser"}),
            )
            .expect("answer_question"),
        "answer_question",
    );
    let (worker, _forward, _) = new_worker(&cluster, &api, &others);
    returned_naming(&api, &worker, "unit-three");
    let inbox = worker.call("read_inbox", json!({}));
    assert!(inbox.to_string().contains("pin the parser"), "{inbox}");
    let (row, _) = board(&coordinator, &item);
    assert_eq!(row["blocks"], json!([]), "{row}");
    assert_eq!(row["bounces"], 0, "{row}");

    end_workers(&coordinator, &[unit, dependent_unit]);
}
