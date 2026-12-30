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

use micold_e2e::fleet::cluster::{Cluster, PortForward};
use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::mcp_tools::{on_daemon, Tools, EACH_SESSION_CLI};
use serde_json::{json, Value};

use crate::harness::restart_orchestrator;
use crate::rig::{
    assert_no_daemon_names, bindings, decide, end_workers, merges, ready_on_both, refusal, start,
    Reviewed, Running, REPO,
};
use crate::support::{claude_sessions_lock, map_project, ok, token_id, tools_in, Api, IDENTITY};

/// The time a changed limit has to reach another open window (SC-006).
const LIMIT_REACHES_OTHERS: Duration = Duration::from_secs(5);

/// The time a worker has to be parked, and to be back after its checks failed (SC-003, SC-005).
const PARKED_OR_BACK_WITHIN: Duration = Duration::from_secs(60);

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

/// The merged `task` is in HANDOFF: the worker that runs now and did not in `before` reports that
/// nothing is left (#3159).
fn hand_off(
    cluster: &Cluster,
    api: &Api,
    coordinator: &str,
    task: &str,
    before: &BTreeSet<(String, String)>,
) {
    api.until("the item is in HANDOFF", Duration::from_secs(120), || {
        (row(api, coordinator, task)["phase"] == "handoff").then_some(())
    });
    let (worker, forward, _) = new_worker(cluster, api, before);
    let answers = json!({"prs_merged":true,"issue":"none"});
    worker.call(
        "report_done",
        json!({"outcome":"succeeded","body":"handed off","handoff":answers}),
    );
    drop((worker, forward));
}

/// Sets the project's limits through the client API.
pub(crate) fn set_limits(api: &Api, plan: u32, implement: u32) {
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
pub(crate) struct DefaultLimits<'a>(pub(crate) &'a Api);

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
pub(crate) fn board(coordinator: &Running<'_>, task: &str) -> (Value, Value) {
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
pub(crate) fn occupancy(board: &Value, phase: &str) -> (Option<u64>, Option<u64>) {
    let phase = &board["phases"][phase];
    (phase["n"].as_u64(), phase["limit"].as_u64())
}

/// What `start_task` refused: `(phase, count, limit)` of the full phase.
pub(crate) fn full(refused: &Value) -> (String, u64, u64) {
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
fn worktree_of(cluster: &Cluster, (daemon, file): &(String, String)) -> String {
    let script = format!(
        "{EACH_SESSION_CLI}if tr '\\0' '\\n' <$p/cmdline | grep -qx -e '{file}'; then \
            readlink $p/cwd; fi; fi; done"
    );
    let dir = on_daemon(cluster, daemon, &script);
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
    ready_on_both(&api);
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
    ready_on_both(&api);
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
        on_daemon(&cluster, &binding.0, &there).trim(),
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
    // The poller reads the failing pull request again, twice: what would ask again has run.
    let reads = || {
        api.fake_control("/__pr_reads", None)["requests"]
            .as_u64()
            .expect("requests")
    };
    let before = reads();
    api.until("two more PR reads", Duration::from_secs(90), || {
        (reads() >= before + 2).then_some(())
    });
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

/// Takes a new fast path item with `issue` to REVIEW/SHIP: its worker reports pull request
/// `issue + 1`, a draft when `draft`, green at `h1`. In a project that merges by itself it may be on
/// its way to DONE.
fn reviewed(
    cluster: &Cluster,
    api: &Api,
    coordinator: &Running<'_>,
    (title, issue): (&str, u64),
    draft: bool,
) -> Reviewed {
    api.fake_control(
        "/__issue",
        Some(&json!({"repo": REPO, "number": issue, "labels": ["fast-path"]})),
    );
    let task = enqueue(coordinator, title, issue);
    let pr = issue + 1;
    script_green(api, pr, "h1", &json!({ "draft": draft }));
    let (_, worker, _forward) = start(cluster, api, coordinator, &task);
    worker.call("report_pr", json!({"number": pr}));
    api.until("the item passed its checks", PARKED_OR_BACK_WITHIN, || {
        let phase = board(coordinator, &task).0["phase"].clone();
        (phase == "review_ship" || phase == "handoff").then_some(())
    });
    Reviewed { task, pr }
}

/// Sets pull request `number` open and green at `head`, with `more` of its script.
fn script_green(api: &Api, number: u64, head: &str, more: &Value) {
    let mut script = json!({"repo": REPO, "number": number, "state": "OPEN", "head": head,
        "checks": [{"name": "build", "conclusion": "SUCCESS"}]});
    for (key, value) in more.as_object().expect("an object") {
        script[key] = value.clone();
    }
    api.fake_control("/__pr", Some(&script));
}

/// `task`'s row over the client API.
fn row(api: &Api, coordinator: &str, task: &str) -> Value {
    let listed = api
        .connect()
        .ask(json!({"type":"list_queue","coordinator":coordinator}));
    let listed = ok(listed.expect("list_queue"), "list_queue");
    let rows = listed["tasks"].as_array().expect("tasks");
    let found = rows.iter().find(|t| t["id"] == json!(task));
    found
        .unwrap_or_else(|| panic!("{task} is not listed: {listed}"))
        .clone()
}

/// Whether a merge needs the owner's approval in the project.
fn require_approval(api: &Api, required: bool) {
    let patched = api
        .connect()
        .ask(json!({"type":"update_project","project":IDENTITY,
        "patch":{"require_approval":required}}));
    ok(patched.expect("update_project"), "require_approval");
}

/// Puts the approval back on when the test ends, passed or not.
struct ApprovalOn<'a>(&'a Cluster);

impl Drop for ApprovalOn<'_> {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            require_approval(&Api::open(self.0), true);
        }
    }
}

/// #2814 M3 (T042, K3, US4): the runtime merges what the owner approved over the API, once and with
/// no agent; a draft is made ready first; requested changes reach the resumed worker; a rejection
/// closes the pull request; a rule of GitHub holds the merge until it is met, also over a restart of
/// the orchestrator; and a project without the approval merges by itself.
#[test]
fn an_approved_item_merges_once_and_a_project_can_do_without_the_approval() {
    let Some(cluster) = cluster_or_skip("coordinator::board") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    ready_on_both(&api);
    let _approval = ApprovalOn(&cluster);
    require_approval(&api, true);
    let stamp = stamp();
    map_token(&api, &format!("gate-{stamp}"));
    let issue = 300_000_000 + 20 * (stamp % 100_000);
    let coordinator = Running::start(&cluster, &api, &format!("gate-{stamp}"), &[IDENTITY]);
    let others = bindings(&cluster);
    let merged = |api: &Api, item: &Reviewed| {
        hand_off(&cluster, api, &coordinator.made.id, &item.task, &others);
        api.until("the item is DONE", Duration::from_secs(90), || {
            (row(api, &coordinator.made.id, &item.task)["phase"] == "done").then_some(())
        });
        assert_eq!(merges(api, item.pr), 1, "one merge request");
    };

    let quiet = |when: &str| {
        api.until(
            &format!("no worker runs {when}"),
            PARKED_OR_BACK_WITHIN,
            || (bindings(&cluster) == others).then_some(()),
        );
    };

    // Nothing merges before the approval, nor for other commits; then the draft is made ready and
    // merged once, and no worker runs for it.
    let first = reviewed(&cluster, &api, &coordinator, ("draft", issue), true);
    let waiting = row(&api, &coordinator.made.id, &first.task);
    assert_eq!(waiting["waiting"]["cause"], "decision", "{waiting}");
    assert_eq!(merges(&api, first.pr), 0);
    let stale = decide(&api, &first, "approve", "h0");
    assert_eq!(stale["reason"], "heads_changed", "{stale}");
    let approved = ok(decide(&api, &first, "approve", "h1"), "decide_task");
    assert_eq!(
        approved["task"]["decision"]["kind"], "approve",
        "{approved}"
    );
    merged(&api, &first);
    // It was approved before its worker was parked: that one is stopped all the same (FR-030).
    quiet("after the merge");

    // Requested changes bring the parked worker back with the note.
    let second = reviewed(&cluster, &api, &coordinator, ("changes", issue + 2), false);
    quiet("in review");
    ok(
        decide(&api, &second, "request_changes", "h1"),
        "decide_task",
    );
    let (worker, forward, _) = new_worker(&cluster, &api, &others);
    returned_naming(&api, &worker, "rename the flag");
    // Its next commit waits for a second person on GitHub.
    script_green(
        &api,
        second.pr,
        "h2",
        &json!({"review": "REVIEW_REQUIRED", "merge_state": "BLOCKED"}),
    );
    worker.call("report_pr", json!({"number": second.pr}));
    drop((worker, forward));
    wait_for_phase(&api, &coordinator, &second.task, "review_ship", 90);

    // A rejection closes the pull request unmerged.
    let third = reviewed(&cluster, &api, &coordinator, ("rejected", issue + 4), false);
    let gone = ok(decide(&api, &third, "reject_close", "h1"), "decide_task");
    assert_eq!(gone["task"]["phase"], "rejected", "{gone}");
    let close = format!("/repos/{REPO}/pulls/{}", third.pr);
    api.until(
        "the pull request is closed",
        Duration::from_secs(60),
        || {
            let seen = api.fake_control("/__requests", None);
            let seen = seen.as_array()?;
            seen.iter()
                .any(|r| r["method"] == "PATCH" && r["path"] == json!(close))
                .then_some(())
        },
    );
    assert_eq!(merges(&api, third.pr), 0);
    quiet("after the rejection");

    // Without the approval a green item merges by itself.
    require_approval(&api, false);
    let fourth = reviewed(&cluster, &api, &coordinator, ("alone", issue + 6), false);
    merged(&api, &fourth);
    quiet("after the automatic merge");
    let done = row(&api, &coordinator.made.id, &fourth.task);
    assert_eq!(done["decision"]["kind"], "auto", "{done}");
    require_approval(&api, true);

    // The rule of GitHub holds the approved second item over a restart; then it merges once.
    let held = ok(decide(&api, &second, "approve", "h2"), "decide_task");
    assert_eq!(held["task"]["waiting"]["cause"], "github_review", "{held}");
    let coordinator_id = coordinator.made.id.clone();
    // A closed unit is named by its session: its `project / worktree` names a live one only.
    let sessions = [&first, &third, &fourth].map(|item| {
        let row = row(&api, &coordinator_id, &item.task);
        row["session"].as_str().expect("a session").to_owned()
    });
    end_workers(&coordinator, &sessions);
    // Its port-forward ends with the pod: the coordinator is removed over a new one below.
    std::mem::forget(coordinator.made);
    cluster
        .delete_orchestrator_pod()
        .expect("delete the orchestrator pod");
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the replacement pod becomes Ready");
    let again = Api::open(&cluster);
    let kept = row(&again, &coordinator_id, &second.task);
    assert_eq!(kept["decision"]["kind"], "approve", "{kept}");
    assert_eq!(merges(&again, second.pr), 0, "GitHub waits for a review");
    script_green(&again, second.pr, "h2", &json!({"review": "APPROVED"}));
    hand_off(&cluster, &again, &coordinator_id, &second.task, &others);
    again.until("the item is DONE", Duration::from_secs(90), || {
        (row(&again, &coordinator_id, &second.task)["phase"] == "done").then_some(())
    });
    assert_eq!(merges(&again, second.pr), 1, "one merge request");
    // The worker that came back to hand off still runs, and would hold a place for the next suite.
    let done = row(&again, &coordinator_id, &second.task);
    let session = done["session"].as_str().expect("a session");
    let ended = coordinator
        .tools
        .result("delete_worktree", json!({"ref": session}));
    assert_eq!(ended["isError"], json!(false), "{ended}");
    let removed = again
        .connect()
        .ask(json!({"type":"remove_coordinator","coordinator":coordinator_id}));
    ok(removed.expect("remove_coordinator"), "remove_coordinator");
}

/// #3155 (SC-014, FR-039): two pull requests in a row. The first merges with more to follow: the item
/// goes back to IMPLEMENT and its worker is told, also over a restart of the orchestrator; only the
/// merge of the second ends it. The project merges by itself.
#[test]
fn a_task_with_two_pull_requests_in_a_row_ends_after_the_second() {
    let Some(cluster) = cluster_or_skip("coordinator::board") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    ready_on_both(&api);
    let _approval = ApprovalOn(&cluster);
    require_approval(&api, false);
    let stamp = stamp();
    map_token(&api, &format!("parts-{stamp}"));
    let issue = 400_000_000 + 10 * (stamp % 100_000);
    let (first, second) = (issue + 1, issue + 2);
    api.fake_control(
        "/__issue",
        Some(&json!({"repo": REPO, "number": issue, "labels": ["fast-path"]})),
    );
    let coordinator = Running::start(&cluster, &api, &format!("parts-{stamp}"), &[IDENTITY]);
    let task = enqueue(&coordinator, "in parts", issue);
    let others = bindings(&cluster);
    script_green(&api, first, "h1", &json!({}));
    let (_, worker, forward) = start(&cluster, &api, &coordinator, &task);
    worker.call("report_pr", json!({"number": first, "more_follows": true}));
    drop((worker, forward));

    wait_for_phase(&api, &coordinator, &task, "implement", 120);
    assert_eq!(merges(&api, first), 1, "one merge request");
    let (worker, _forward, _) = new_worker(&cluster, &api, &others);
    returned_naming(&api, &worker, "part_merged");

    restart_orchestrator(&api);
    let again = Api::open(&cluster);
    let coordinator_id = coordinator.made.id.clone();
    again.until(
        "the item is still in IMPLEMENT after the restart",
        Duration::from_secs(180),
        || {
            let listed = again.try_connect().and_then(|mut ws| {
                ws.ask(json!({"type":"list_queue","coordinator":coordinator_id}))
                    .ok()
            })?;
            let rows = listed["tasks"].as_array()?;
            let row = rows.iter().find(|t| t["id"] == json!(task))?;
            (row["phase"] == "implement").then_some(())
        },
    );

    script_green(&again, second, "h2", &json!({}));
    // The worker's daemon links again a moment after the restart.
    again.until("the report is taken", Duration::from_secs(90), || {
        let answer = worker.result("report_pr", json!({"number": second}));
        (answer["isError"] == json!(false)).then_some(())
    });
    hand_off(&cluster, &again, &coordinator_id, &task, &others);
    again.until("the item is DONE", Duration::from_secs(120), || {
        (row(&again, &coordinator_id, &task)["phase"] == "done").then_some(())
    });
    assert_eq!(merges(&again, second), 1, "one merge request");
    // A closed unit is named by its session: its `project / worktree` names a live one only.
    let done = row(&again, &coordinator_id, &task);
    let session = done["session"].as_str().expect("a session").to_owned();
    end_workers(&coordinator, &[session]);
}
