//! Failed checks and merge conflicts that reach the worker by themselves (#3072), on both dialects.

use std::time::Duration;

use micold_core::access::auth::Role;
use micold_core::coordination::board::{AutoFix, DecisionKind, Gate};
use micold_core::coordination::message::{MessageState, MessageStore, StoredMessage};
use micold_core::coordination::pr_monitor::{CheckLink, Ci, Mergeable, PrDetails, PrState};
use micold_core::coordination::queue::Enqueue;
use micold_core::coordination::unit::{UnitId, UnitState};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore;
use micold_core::platform::client_api::messages::QuestionRow;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_orchestrator::coordination::board::{report_answer, reported, wall_ms};
use micold_orchestrator::coordination::board_sessions::needed_units;
use micold_orchestrator::coordination::board_store::Reads;
use micold_orchestrator::coordination::messages::{serve, Caller, MessageEnv};
use micold_orchestrator::coordination::operations::{
    answer_go_ahead, answer_question, hold_task, resume_task,
};
use micold_orchestrator::coordination::pr_monitors_store::Registered;
use micold_orchestrator::coordination::queue::boot;
use micold_orchestrator::coordination::queue_store::SqlQueueStore;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use super::board::{each, jaro, report_ms, World};
use super::ws_coordinators::{audited, register};
use super::ws_support::{authed, Api, Ws};

const PROJECT: &str = "remote:github.com/acme/a";

const METHOD: &str = "merge origin/release/2 into your branch (no rebase, no force push), resolve \
                      the conflict, push, then call report_pr again";

/// A pull request into `release/2` that conflicts with it.
fn conflict() -> PrDetails {
    PrDetails {
        mergeable: Mergeable::Conflicting,
        base: Some("release/2".to_owned()),
        ..PrDetails::default()
    }
}

/// `details` with the failed check `build`.
fn failed(details: PrDetails) -> PrDetails {
    PrDetails {
        checks: vec![CheckLink {
            name: "build".to_owned(),
            url: None,
        }],
        checks_key: "t1".to_owned(),
        ..details
    }
}

fn next(body: &Value) -> &str {
    body["next"].as_str().unwrap()
}

impl World {
    fn look(&self, monitor: &str, details: PrDetails, head: &str, ci: Ci) {
        self.store_read(monitor, details, head, ci);
        self.advance();
    }

    /// What the worker of `task` was told of its return.
    fn told(&self, task: &str) -> Vec<Value> {
        self.bodies("returned", Some(&format!("s-{task}")))
    }

    /// A task at work whose pull request is watched and was not reported; its unit and monitor.
    fn at_work(&self, task: &str) -> (String, String) {
        let unit = self.planned(task);
        let made = self
            .prs
            .register("c1", "a", "repo", 12, Some(&unit), self.now)
            .unwrap();
        let Registered::Monitor(m) = made else {
            panic!("watched elsewhere");
        };
        (unit, m.id)
    }

    /// Runs the board and ends before anything is told.
    fn stops_before_it_tells(&self) {
        let units = self.units.units().unwrap();
        let reads = Reads {
            units: &units,
            selections: &Default::default(),
            registry: None,
            removed: None,
            lost: None,
            back: None,
            daemons: None,
            fresh: false,
            now: self.now,
        };
        self.queue.advance(reads).unwrap();
    }
}

#[test]
fn a_conflict_returns_the_task_once_and_names_the_method() {
    each(|w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let monitor = w.report(&task, 12);
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        assert_eq!(w.phase(&task), "implement");
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        boot(&w.env()).unwrap();
        let told = w.told(&task);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["cause"], "conflict");
        let pr = &told[0]["prs"][0];
        assert_eq!(
            (&pr["base"], &pr["conflict"]),
            (&json!("release/2"), &json!(true))
        );
        assert_eq!(next(&told[0]), METHOD);
        assert_eq!(
            (&told[0]["rule"], &pr["cleared"]),
            (&json!(FIX_RULE), &json!(true))
        );
        // Its base is not known.
        let unnamed = PrDetails {
            base: None,
            ..conflict()
        };
        let other = w.add("b", "two", None);
        w.planned(&other);
        let monitor = w.report(&other, 13);
        w.look(&monitor, unnamed, "h1", Ci::Pending);
        let told = w.told(&other);
        assert!(
            next(&told[0]).starts_with("merge its base branch into your branch"),
            "{told:?}"
        );
    });
}

#[test]
fn failed_checks_and_a_conflict_are_one_message_with_both_steps() {
    each(|w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let monitor = w.report(&task, 12);
        w.look(&monitor, failed(conflict()), "h1", Ci::Failing);
        let told = w.told(&task);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["cause"], "checks_failed");
        let pr = &told[0]["prs"][0];
        assert_eq!(
            (&pr["checks"][0]["name"], &pr["conflict"]),
            (&json!("build"), &json!(true))
        );
        assert!(next(&told[0]).contains("fix what failed"), "{told:?}");
        assert!(next(&told[0]).contains(METHOD), "{told:?}");
    });
}

#[test]
fn a_conflict_at_work_is_told_once_and_the_task_stays() {
    each(|w| {
        let task = w.add("a", "one", None);
        let (_, monitor) = w.at_work(&task);
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        boot(&w.env()).unwrap();
        assert_eq!(w.phase(&task), "implement");
        let told = w.told(&task);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["cause"], "conflict");
        assert_eq!(told[0]["prs"][0]["head"], "h1");
        assert_eq!(next(&told[0]), METHOD);
        assert_eq!(
            w.events("returned")[0].1,
            format!("returned:{task}:conflict:1")
        );
        // The next commit that conflicts, and the same one after it was clear, are news.
        w.look(&monitor, conflict(), "h2", Ci::Pending);
        assert_eq!(w.told(&task).len(), 2);
        let clear = PrDetails {
            mergeable: Mergeable::Mergeable,
            ..PrDetails::default()
        };
        w.look(&monitor, clear, "h2", Ci::Pending);
        assert_eq!(w.told(&task).len(), 2);
        w.look(&monitor, conflict(), "h2", Ci::Pending);
        assert_eq!(w.told(&task).len(), 3);
    });
}

#[test]
fn a_report_with_the_same_conflict_is_refused_and_a_new_commit_is_not() {
    each(|w| {
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        let monitor = w.report(&task, 12);
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        let at = wall_ms();
        w.store_read(&monitor, conflict(), "h1", Ci::Passing);
        let refused = reported(&w.env(), &unit, at).unwrap_err();
        assert_eq!(refused.code, "conflict_not_resolved");
        for named in ["repo#12", "h1", METHOD] {
            assert!(refused.message.contains(named), "{}", refused.message);
        }
        assert_eq!(w.stored(&task).reported_at, None);
        assert_eq!(w.phase(&task), "implement");
        // GitHub computes it anew: the pull request is named all the same.
        let at = wall_ms();
        w.store_read(&monitor, PrDetails::default(), "h1", Ci::Passing);
        let refused = reported(&w.env(), &unit, at).unwrap_err();
        assert_eq!(refused.code, "conflict_not_resolved");
        assert!(refused.message.contains("repo#12"), "{}", refused.message);
        let at = wall_ms();
        w.store_read(&monitor, PrDetails::default(), "h2", Ci::Pending);
        reported(&w.env(), &unit, at).unwrap();
        assert_eq!(w.phase(&task), "ci");
    });
}

#[test]
fn a_report_with_the_same_checks_and_conflict_names_both() {
    each(|w| {
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        let monitor = w.report(&task, 12);
        w.look(&monitor, failed(conflict()), "h1", Ci::Failing);
        let at = wall_ms();
        w.store_read(&monitor, failed(conflict()), "h1", Ci::Failing);
        let refused = reported(&w.env(), &unit, at).unwrap_err();
        assert_eq!(refused.code, "checks_still_failed");
        for named in ["build", METHOD] {
            assert!(refused.message.contains(named), "{}", refused.message);
        }
    });
}

#[test]
fn a_report_that_is_read_later_and_still_conflicts_is_told_once() {
    each(|w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let monitor = w.report(&task, 12);
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        w.prs_read_later(&task);
        assert_eq!(w.told(&task).len(), 1);
        w.look(&monitor, conflict(), "h1", Ci::Pending);
        w.advance();
        boot(&w.env()).unwrap();
        assert_eq!(w.phase(&task), "implement");
        let told = w.told(&task);
        assert_eq!(told.len(), 2, "{told:?}");
        assert_eq!(told[1]["cause"], "conflict_not_resolved");
        assert_eq!(told[1]["prs"][0]["base"], "release/2");
        assert_eq!(next(&told[1]), METHOD);
    });
}

/// The process ends after the board is stored and before it tells: the boot builds the message from what
/// was stored, not from the check that runs again.
#[test]
fn a_return_told_at_the_next_boot_names_what_it_rested_on() {
    each(|w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let monitor = w.report(&task, 12);
        w.store_read(&monitor, failed(conflict()), "h1", Ci::Failing);
        w.stops_before_it_tells();
        assert_eq!(w.phase(&task), "implement");
        assert_eq!(w.told(&task).len(), 0);
        w.store_read(&monitor, conflict(), "h1", Ci::Pending);
        for _ in 0..2 {
            boot(&w.env()).unwrap();
        }
        let told = w.told(&task);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["prs"][0]["checks"][0]["name"], "build");
        assert_eq!(told[0]["prs"][0]["conflict"], true);
        assert!(next(&told[0]).contains(METHOD), "{told:?}");
    });
}

#[test]
fn a_conflict_at_work_that_was_not_told_is_told_at_the_next_boot() {
    each(|w| {
        let task = w.add("a", "one", None);
        let (_, monitor) = w.at_work(&task);
        w.store_read(&monitor, conflict(), "h1", Ci::Pending);
        w.stops_before_it_tells();
        assert_eq!(w.told(&task).len(), 0);
        for _ in 0..2 {
            boot(&w.env()).unwrap();
        }
        let told = w.told(&task);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["prs"][0]["base"], "release/2");
        assert_eq!(next(&told[0]), METHOD);
    });
}

#[test]
fn the_answer_about_failed_checks_names_the_conflict_that_came_meanwhile() {
    each(|w| {
        let task = w.add("a", "one", None);
        let (_, monitor) = w.at_the_bounce_limit(&task);
        let before = w.told(&task).len();
        w.look(&monitor, failed(conflict()), "h3", Ci::Failing);
        assert_eq!(w.told(&task).len(), before, "the user is asked");
        let request = w.bounce_question().0.message.request_id;
        let env = MessageEnv {
            messages: &w.messages,
            units: &*w.units,
            now: w.now,
        };
        let asked = ["c1".to_owned()];
        answer_question::by_user(&w.queue, &env, &asked, &request, "jo", Some("go on"), None)
            .unwrap();
        w.advance();
        w.advance();
        let told = w.told(&task);
        assert_eq!(told.len(), before + 1, "{told:?}");
        let pr = &told[before]["prs"][0];
        assert_eq!(
            (&pr["checks"][0]["name"], &pr["conflict"]),
            (&json!("build"), &json!(true))
        );
        assert!(next(&told[before]).contains(METHOD), "{told:?}");
    });
}

/// A socket's request about either value.
fn set_all(coordinator: &str, on: bool) -> Value {
    json!({"id": 10, "type": "set_coordinator_auto_fix", "coordinator": coordinator, "on": on})
}

/// See [`set_all`].
fn set_one(task: &str, value: &str) -> Value {
    json!({"id": 11, "type": "set_task_auto_fix", "task": task, "value": value})
}

/// An orchestrator with the coordinator `api` and its tasks `one` and `two` in TODO.
async fn office() -> (Api, String, [String; 2]) {
    let api = Api::start_with_tokens(ws_options(Role::Owner), |_, _| {}).await;
    let mut ws = api.client().await;
    register(&mut ws, &[PROJECT]).await;
    let made = json!({"id": 1, "type": "create_coordinator", "name": "api", "projects": [PROJECT]});
    let made = ws.ask(made).await;
    let coordinator = made["coordinator"]["id"].as_str().unwrap().to_owned();
    assert_eq!(made["coordinator"]["auto_fix"], true, "{made}");
    let (dir, queue) = (api.orchestrator.dir.path().to_owned(), coordinator.clone());
    let add = move || {
        let db = StoreHandle::open_sqlite(&dir).unwrap();
        let store = SqlQueueStore::new(db, TenantId::default());
        ["one", "two"].map(|title| {
            let new = Enqueue {
                project: PROJECT,
                title,
                brief: "go",
                after: None,
            };
            let made = store.enqueue(&queue, new, &[PROJECT.to_owned()], 5);
            made.unwrap().unwrap().task.id
        })
    };
    let tasks = tokio::task::spawn_blocking(add).await.unwrap();
    (api, coordinator, tasks)
}

fn ws_options(role: Role) -> ApiOptions {
    ApiOptions {
        poll: Duration::from_millis(50),
        ..authed(role)
    }
}

/// What the clients see: the value of the only coordinator, and of its tasks in queue order.
async fn shown(ws: &mut Ws) -> (Value, Vec<Value>) {
    let snapshot = ws.ask(json!({"id": 12, "type": "subscribe"})).await["snapshot"].clone();
    let tasks = snapshot["tasks"].as_array().unwrap().iter();
    let tasks = tasks.map(|t| t["auto_fix"].clone()).collect();
    (snapshot["coordinators"][0]["auto_fix"].clone(), tasks)
}

/// Waits until the clients see `want`: the feed follows a change, it does not come with the answer.
async fn shows(ws: &mut Ws, want: &(Value, Vec<Value>)) {
    let mut last = shown(ws).await;
    for _ in 0..200 {
        if last == *want {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        last = shown(ws).await;
    }
    assert_eq!(last, *want);
}

fn row(value: &str, in_force: bool) -> Value {
    json!({"value": value, "in_force": in_force})
}

async fn audit(api: &Api) -> Vec<(String, String, String, String)> {
    audited(api.orchestrator.dir.path(), |a| a.ends_with("auto_fix_set")).await
}

/// US3.1, US3.3, US3.4, FR-001 to FR-003, FR-005, FR-032.
#[tokio::test(flavor = "multi_thread")]
async fn a_user_sets_both_values_and_a_restart_keeps_them() {
    let (api, coordinator, [one, two]) = office().await;
    let mut ws = api.client().await;
    let (all, tasks) = shown(&mut ws).await;
    assert_eq!(all, true, "nobody set it");
    assert_eq!(tasks, [row("default", true), row("default", true)]);

    let set = ws.ask(set_one(&one, "on")).await;
    assert_eq!(set["task"]["auto_fix"], row("on", true), "{set}");
    let set = ws.ask(set_all(&coordinator, false)).await;
    assert_eq!(set["coordinator"]["auto_fix"], false, "{set}");
    let kept = (json!(false), vec![row("on", true), row("default", false)]);
    // The default follows.
    shows(&mut ws, &kept).await;
    // The same values again.
    assert_eq!(ws.ask(set_one(&one, "on")).await["type"], "task");
    assert_eq!(
        ws.ask(set_all(&coordinator, false)).await["type"],
        "coordinator"
    );

    let dir = api.stop().await;
    let api = Api::start_tokens_in(dir, ws_options(Role::Operator), |_, _| {}).await;
    let mut ws = api.client().await;
    shows(&mut ws, &kept).await;
    let set = ws.ask(set_one(&two, "off")).await;
    assert_eq!(set["task"]["auto_fix"], row("off", false), "{set}");
    ws.ask(set_one(&one, "default")).await;
    let set = ws.ask(set_all(&coordinator, true)).await;
    assert_eq!(set["coordinator"]["auto_fix"], true, "{set}");
    let back = (json!(true), vec![row("default", true), row("off", false)]);
    shows(&mut ws, &back).await;

    // The entry names the user, not the role.
    let entry = |action: &str, target: &str, detail: &str| {
        let text = ["test-user", action, target, detail].map(str::to_owned);
        <(String, String, String, String)>::from(text)
    };
    let (of_all, of_one) = ("coordinator.auto_fix_set", "task.auto_fix_set");
    assert_eq!(
        audit(&api).await,
        [
            entry(of_one, &one, "before=default after=on"),
            entry(of_all, &coordinator, "before=on after=off"),
            entry(of_one, &two, "before=default after=off"),
            entry(of_one, &one, "before=on after=default"),
            entry(of_all, &coordinator, "before=off after=on"),
        ]
    );
}

/// A change of a coordinator's value reaches the other clients with the tasks that follow it.
#[tokio::test(flavor = "multi_thread")]
async fn the_other_clients_hear_of_a_change() {
    let (api, coordinator, [one, _]) = office().await;
    let mut other = api.client().await;
    other.ask(json!({"id": 1, "type": "subscribe"})).await;
    api.client().await.ask(set_all(&coordinator, false)).await;
    let mut heard = Vec::new();
    let want = [(coordinator, json!(false)), (one, row("default", false))];
    let all = async {
        while !want.iter().all(|w| heard.contains(w)) {
            for change in other.changes().await {
                let value = &change["entity"]["value"];
                let id = value["id"].as_str().unwrap_or_default().to_owned();
                heard.push((id, value["auto_fix"].clone()));
            }
        }
    };
    let in_time = tokio::time::timeout(Duration::from_secs(10), all).await;
    assert!(in_time.is_ok(), "{heard:?}");
}

/// US3.6, FR-003, FR-032.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_change_stores_and_audits_nothing() {
    let (api, coordinator, [one, two]) = office().await;
    let mut ws = api.client().await;
    let ended = json!({"id": 2, "type": "cancel_queue_task", "task": two});
    assert_eq!(ws.ask(ended).await["task"]["phase"], "cancelled");
    for (request, code, reason) in [
        (set_all("ghost", false), "not_found", None),
        (set_all("implicit", false), "refused", Some("reserved_name")),
        (set_one("ghost", "off"), "refused", Some("not_found")),
        (set_one(&two, "off"), "refused", Some("task_finished")),
    ] {
        let refused = ws.ask(request).await;
        let got = (refused["code"].as_str(), refused["reason"].as_str());
        assert_eq!(got, (Some(code), reason), "{refused}");
    }
    let dir = api.stop().await;
    let api = Api::start_tokens_in(dir, ws_options(Role::Viewer), |_, _| {}).await;
    let mut ws = api.client().await;
    for request in [set_all(&coordinator, false), set_one(&one, "off")] {
        let refused = ws.ask(request).await;
        assert_eq!(refused["code"], "forbidden", "{refused}");
    }
    let (all, tasks) = shown(&mut ws).await;
    assert_eq!((all, &tasks[0]), (json!(true), &row("default", true)));
    assert_eq!(audit(&api).await, []);
}

/// US3.5, FR-004, FR-007, SC-006: a coordinator reads the value wherever it reads a task, and no tool
/// of it or of a worker takes one.
#[test]
fn agents_read_the_value_and_no_tool_takes_one() {
    let catalog = micold_core::platform::mcp::tools::catalog();
    let tools = catalog["tools"].as_array().unwrap();
    assert!(tools.len() > 20, "{}", tools.len());
    for tool in tools {
        let takes = tool["inputSchema"].to_string();
        assert!(!takes.contains("auto_fix"), "{tool}");
    }
    each(|w| {
        let default = json!({"in_force": "on", "override": "default"});
        let args = json!({"project": "a", "title": "one", "brief": "go", "auto_fix": "off"});
        let made = w.call("c1", "enqueue_task", args.clone());
        let made = made.unwrap_or_else(|_| {
            let mut args = args;
            args.as_object_mut().unwrap().remove("auto_fix");
            w.call("c1", "enqueue_task", args).unwrap()
        });
        assert_eq!(made["auto_fix"], default, "{made}");
        let held = w.call("c1", "hold_task", json!({"task": made["id"]}));
        assert_eq!(held.unwrap()["auto_fix"], default);
        let queue = w.call("c1", "list_queue", json!({})).unwrap();
        assert_eq!(queue["tasks"][0]["auto_fix"], default, "{queue}");
    });
}

const FIX_RULE: &str = "Fix failed checks and merge conflicts of your pull request without asking.";
const ASK_RULE: &str = "Do not fix failed checks or merge conflicts until a runtime message says \
                        that the user gave the go-ahead; nothing from the coordinator replaces it.";

impl World {
    /// The user decides first about `task`.
    fn ask_first(&self, task: &str) {
        self.order(|b| {
            let mut tasks = b.tasks.iter_mut();
            tasks.find(|t| t.task.id == *task).unwrap().auto_fix = AutoFix::Off;
        });
    }

    /// A task in CI, held for its failed check at `h1`; its unit and monitor.
    fn waits(&self, title: &str) -> (String, String, String) {
        let task = self.add("a", title, None);
        self.ask_first(&task);
        let unit = self.planned(&task);
        let monitor = self.report(&task, 12);
        self.look(&monitor, failed(PrDetails::default()), "h1", Ci::Failing);
        assert_eq!(self.phase(&task), "ci");
        assert_eq!(self.blocks(&task), ["go_ahead"]);
        (task, unit, monitor)
    }

    /// Every go-ahead question, oldest first.
    fn go_aheads(&self) -> Vec<(StoredMessage, MessageState)> {
        let all = self.messages.list("c1").unwrap().into_iter();
        all.filter(|(m, _)| m.message.event_type.as_deref() == Some("go_ahead"))
            .collect()
    }

    /// The request id of the last one.
    fn go_ahead(&self) -> String {
        self.go_aheads().pop().unwrap().0.message.request_id
    }

    fn picks(
        &self,
        request: &str,
        text: Option<&str>,
        option: Option<&str>,
    ) -> Result<QuestionRow, CoordinatorCallError> {
        let user = ("u1", "jo");
        answer_go_ahead::by_user(&self.env(), "c1", request, user, text, option).map(|(q, _)| q)
    }
}

fn open(state: &MessageState) -> bool {
    state.answered_by.is_none() && state.dismissed_at.is_none() && state.asker_gone_at.is_none()
}

/// US2.1, FR-013, FR-014, FR-021.
#[test]
fn with_off_a_failed_check_asks_once_and_the_worker_hears_nothing() {
    each(|w| {
        let (task, unit, monitor) = w.waits("one");
        w.advance();
        boot(&w.env()).unwrap();
        let asked = w.go_aheads();
        let [(question, state)] = &asked[..] else {
            panic!("one question: {asked:?}");
        };
        assert_eq!(question.message.request_id, format!("go_ahead:{task}:1"));
        assert_eq!(question.message.options, ["Go on", "Leave it"]);
        assert_eq!(question.message.unit.as_ref(), Some(&unit));
        for named in [task.as_str(), "repo#12", "h1", "build"] {
            assert!(question.message.body.contains(named), "{question:?}");
        }
        assert!(state.escalated_at.is_some() && open(state), "{state:?}");
        assert!(w.told(&task).is_empty());
        let blocked = w.bodies("item_blocked", None);
        assert_eq!(blocked.len(), 1, "{blocked:?}");
        assert_eq!(blocked[0]["cause"], "go_ahead");
        assert!(next(&blocked[0]).contains("only the user answers it"));
        // Its worker may end its turn: the unit is parked, so its silence is not `stuck`.
        assert!(!needed_units(&w.env()).unwrap().contains(&unit));
        let answer = report_answer(&w.env(), &unit).unwrap().unwrap();
        assert_eq!(answer["rule"], ASK_RULE);
        for told in ["the user is asked", "End your turn", "`returned`"] {
            assert!(next(&answer).contains(told), "{answer}");
        }

        // More trouble: another question in its place, and nothing more to the coordinator.
        w.look(&monitor, failed(conflict()), "h1", Ci::Failing);
        let asked = w.go_aheads();
        assert_eq!(asked.len(), 2, "{asked:?}");
        assert_eq!((open(&asked[0].1), open(&asked[1].1)), (false, true));
        let body = &asked[1].0.message.body;
        assert!(body.contains("conflicts with release/2"), "{body}");
        assert_eq!(w.bodies("item_blocked", None).len(), 1);
        let refused = w.picks(&format!("go_ahead:{task}:1"), None, Some("Go on"));
        assert_eq!(refused.unwrap_err().code, "question_closed");

        let stopped = UnitId::new(&unit);
        w.units.set_state(&stopped, UnitState::Stopped).unwrap();
        w.advance();
        assert!(open(&w.go_aheads()[1].1), "it waits for the user");
    });
}

/// US2.2, FR-015, FR-020, FR-026, FR-032.
#[test]
fn go_on_returns_the_task_with_its_trouble_and_counts_nothing() {
    each(|w| {
        let (task, unit, monitor) = w.waits("one");
        let request = w.go_ahead();
        for (text, option) in [
            (Some("yes, fix it"), None),
            (None, Some("go on")),
            (Some("Go on"), Some("Go on")),
            (None, None),
        ] {
            let refused = w.picks(&request, text, option).unwrap_err();
            assert_eq!(refused.code, "invalid_answer");
        }
        assert!(open(&w.go_aheads()[0].1));
        let row = w.picks(&request, None, Some("Go on")).unwrap();
        assert_eq!(row.answer.as_deref(), Some("Go on"));
        assert_eq!(w.phase(&task), "implement");
        assert_eq!(w.blocks(&task), [""; 0]);
        assert_eq!(w.stored(&task).bounces, 0);
        let told = w.told(&task);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["cause"], "checks_failed");
        assert_eq!(told[0]["go_ahead"], json!({"by": "user"}));
        assert_eq!(told[0]["prs"][0]["cleared"], true);
        assert_eq!(told[0]["rule"], ASK_RULE);
        assert!(next(&told[0]).starts_with("fix what failed"), "{told:?}");
        let audited = w.audited();
        let entries = audited.iter().filter(|e| e[1] == "task.go_ahead");
        let entries: Vec<_> = entries.collect();
        assert_eq!(
            entries,
            [&["u1", "task.go_ahead", &task].map(str::to_owned)]
        );

        let refused = w.picks(&request, None, Some("Leave it")).unwrap_err();
        assert_eq!(refused.code, "already_answered");
        for named in ["jo", "Go on"] {
            assert!(refused.message.contains(named), "{}", refused.message);
        }
        // The same failure again: refused with the rule. The conflict beside it was not asked about.
        let at = wall_ms();
        w.store_read(&monitor, failed(conflict()), "h1", Ci::Failing);
        let refused = reported(&w.env(), &unit, at).unwrap_err();
        assert_eq!(refused.code, "checks_still_failed");
        assert!(refused.message.ends_with(ASK_RULE), "{}", refused.message);
        // The rule names conflicts too.
        let also = "It also conflicts";
        assert!(!refused.message.contains(also), "{}", refused.message);
    });
}

#[test]
fn leave_it_keeps_the_task_held_and_asks_no_more_of_the_same() {
    each(|w| {
        let (task, _, monitor) = w.waits("one");
        w.picks(&w.go_ahead(), None, Some("Leave it")).unwrap();
        w.look(&monitor, failed(PrDetails::default()), "h1", Ci::Failing);
        assert_eq!(w.phase(&task), "ci");
        assert_eq!(w.blocks(&task), ["go_ahead"]);
        assert_eq!(w.go_aheads().len(), 1);
        assert!(w.told(&task).is_empty());
    });
}

#[test]
fn of_two_answers_at_once_the_first_wins() {
    each(|w| {
        let (task, ..) = w.waits("one");
        let request = w.go_ahead();
        let gate = std::sync::Barrier::new(2);
        let answers = ["Go on", "Leave it"];
        let done: Vec<_> = std::thread::scope(|s| {
            let runs = answers.map(|option| {
                let (w, gate, request) = (&w, &gate, &request);
                s.spawn(move || {
                    gate.wait();
                    w.picks(request, None, Some(option)).map_err(|e| e.code)
                })
            });
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        });
        let lost: Vec<_> = done.iter().filter_map(|r| r.as_ref().err()).collect();
        assert_eq!(lost, ["already_answered"], "{done:?}");
        let went_on = done[0].is_ok();
        let phase = if went_on { "implement" } else { "ci" };
        assert_eq!(w.phase(&task), phase);
        assert_eq!(w.told(&task).len(), usize::from(went_on));
    });
}

/// US2.8, FR-015.
#[test]
fn no_agent_answers_or_escalates_the_question() {
    each(|w| {
        w.waits("one");
        let args = json!({"request_id": w.go_ahead(), "option": "Go on"}).to_string();
        let coordinator = Caller::Coordinator {
            id: "c1".to_owned(),
            session: "cs".to_owned(),
        };
        for tool in ["answer_question", "escalate_question"] {
            let refused = serve(&w.env(), &coordinator, tool, &args).unwrap_err();
            assert_eq!(refused.code, "user_only", "{tool}");
        }
        assert!(open(&w.go_aheads()[0].1));
    });
}

/// FR-013: no new approval while held; an earlier one waits and is void with the return or a commit.
#[test]
fn a_held_task_is_not_approved_and_not_merged() {
    for returns in [true, false] {
        each(|w| {
            let (task, monitor) = w.in_review();
            w.ask_first(&task);
            w.asks(&task, DecisionKind::Approve, "h1").unwrap();
            w.look(&monitor, failed(PrDetails::default()), "h1", Ci::Failing);
            assert_eq!(w.phase(&task), "review_ship");
            assert_eq!(w.blocks(&task), ["go_ahead"]);
            assert!(w.decisions(&task)[0].decision.open, "it is kept");
            assert_eq!(w.queue.board(&[]).unwrap().gate(&task), Gate::Blocked);
            if returns {
                w.picks(&w.go_ahead(), None, Some("Go on")).unwrap();
                assert_eq!(w.phase(&task), "implement");
            } else {
                w.look(&monitor, PrDetails::default(), "h2", Ci::Pending);
                assert_eq!(w.phase(&task), "ci");
                assert!(!open(&w.go_aheads()[0].1), "it is over");
            }
            assert!(!w.decisions(&task)[0].decision.open, "it is void");
        });
    }
    each(|w| {
        let (task, monitor) = w.in_review();
        w.ask_first(&task);
        w.look(&monitor, failed(PrDetails::default()), "h1", Ci::Failing);
        let refused = w.asks(&task, DecisionKind::Approve, "h1");
        assert_eq!(refused, Err("waits_for_go_ahead".to_owned()));
        assert_eq!(w.decisions(&task), []);
    });
}

/// US2.9: requested changes return the task; the failed check is named as one to leave alone.
#[test]
fn requested_changes_return_a_held_task_without_its_trouble() {
    each(|w| {
        let (task, monitor) = w.in_review();
        w.ask_first(&task);
        w.look(&monitor, failed(PrDetails::default()), "h1", Ci::Failing);
        w.asks(&task, DecisionKind::Changes, "h1").unwrap();
        assert_eq!(w.phase(&task), "implement");
        let told = w.told(&task);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["cause"], "changes_requested");
        assert_eq!(told[0]["prs"][0]["cleared"], false);
        assert_eq!(told[0]["go_ahead"], Value::Null);
        let do_not = "Do not fix the failed checks or the conflict of repo#12";
        assert!(next(&told[0]).contains(do_not), "{told:?}");
        assert!(!open(&w.go_aheads()[0].1));
    });
}

impl World {
    /// What the coordinator was told of each wait that ended.
    fn ends(&self) -> Vec<Value> {
        self.bodies("go_ahead_ended", None)
    }

    /// The user turns `task` ON.
    fn turn_on(&self, task: &str) {
        self.order(|b| {
            let mut tasks = b.tasks.iter_mut();
            tasks.find(|t| t.task.id == *task).unwrap().auto_fix = AutoFix::On;
        });
    }
}

/// The checks of the pull request pass.
fn green(w: &World, monitor: &str, head: &str) {
    w.store_read(monitor, PrDetails::default(), head, Ci::Passing);
}

/// FR-019: the question of the old trouble closes where the new one is stored.
#[test]
fn a_new_trouble_replaces_the_question_before_anything_is_told() {
    each(|w| {
        let (_, _, monitor) = w.waits("one");
        w.store_read(&monitor, failed(conflict()), "h1", Ci::Failing);
        w.stops_before_it_tells();
        let asked = w.go_aheads();
        assert_eq!(asked.len(), 2, "{asked:?}");
        assert_eq!((open(&asked[0].1), open(&asked[1].1)), (false, true));
    });
}

type End = fn(&World, &str, &str);

/// FR-021: once for each wait, with why, also when the process ends before anything is told.
#[test]
fn the_end_of_a_wait_is_told_once_with_why() {
    let cases: [(&str, End); 5] = [
        ("go_on", |w, _, _| {
            w.picks(&w.go_ahead(), None, Some("Go on")).unwrap();
        }),
        ("cleared", |w, _, monitor| {
            green(w, monitor, "h1");
            w.stops_before_it_tells();
        }),
        ("new_commit", |w, _, monitor| {
            w.store_read(monitor, PrDetails::default(), "h2", Ci::Pending);
            w.stops_before_it_tells();
        }),
        ("setting_on", |w, task, _| w.turn_on(task)),
        ("ended", |w, _, monitor| {
            w.read(monitor, PrState::Merged, Ci::Passing);
        }),
    ];
    for (outcome, end) in cases {
        each(|w| {
            let (task, _, monitor) = w.waits("one");
            assert!(w.ends().is_empty());
            end(&w, &task, &monitor);
            for _ in 0..2 {
                boot(&w.env()).unwrap();
            }
            let told = w.ends();
            assert_eq!(told.len(), 1, "{outcome}: {told:?}");
            assert_eq!(told[0]["outcome"], outcome);
            assert_eq!(told[0]["task"]["id"], json!(task), "{outcome}");
            assert!(!open(&w.go_aheads()[0].1), "{outcome}");
        });
    }
    each(|w| {
        let (task, monitor) = w.in_review();
        w.ask_first(&task);
        w.look(&monitor, failed(PrDetails::default()), "h1", Ci::Failing);
        w.asks(&task, DecisionKind::Changes, "h1").unwrap();
        boot(&w.env()).unwrap();
        let told = w.ends();
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["outcome"], "changes_requested");
    });
}

/// SC-005: the checks run again when the user turns the task ON; what it was held for returns it.
#[test]
fn on_while_the_checks_run_again_returns_the_task_with_the_check_it_waited_for() {
    each(|w| {
        let (task, _, monitor) = w.waits("one");
        w.look(&monitor, PrDetails::default(), "h1", Ci::Pending);
        w.turn_on(&task);
        assert_eq!(w.phase(&task), "implement");
        boot(&w.env()).unwrap();
        let told = w.told(&task);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["prs"][0]["checks"][0]["name"], "build");
        assert_eq!(told[0]["prs"][0]["cleared"], true);
        assert_eq!(told[0]["rule"], FIX_RULE);
    });
}

/// A wait that ended leaves no check behind: not for a resume, a later question or ON.
#[test]
fn a_check_of_a_wait_that_ended_is_not_named_again() {
    each(|w| {
        let (task, _, monitor) = w.waits("one");
        w.look(&monitor, PrDetails::default(), "h2", Ci::Pending);
        hold_task::run(&w.env(), &jaro(), &task).unwrap();
        resume_task::run(&w.env(), &jaro(), &task).unwrap();
        w.turn_on(&task);
        w.advance();
        assert!(w.told(&task).is_empty(), "{:?}", w.told(&task));
        w.ask_first(&task);
        w.look(&monitor, conflict(), "h2", Ci::Pending);
        let asked = w.go_aheads();
        let body = &asked.last().unwrap().0.message.body;
        assert!(open(&asked.last().unwrap().1), "{asked:?}");
        assert!(!body.contains("build"), "{body}");
    });
    each(|w| {
        let (task, unit, monitor) = w.waits("one");
        w.picks(&w.go_ahead(), None, Some("Go on")).unwrap();
        w.store_read(&monitor, PrDetails::default(), "h2", Ci::Pending);
        reported(&w.env(), &unit, report_ms()).unwrap();
        w.store_read(&monitor, PrDetails::default(), "h2", Ci::Pending);
        w.advance();
        assert_eq!(w.phase(&task), "ci");
        w.turn_on(&task);
        w.advance();
        assert_eq!(w.told(&task).len(), 1, "{:?}", w.told(&task));
        assert_eq!(w.go_aheads().len(), 1);
    });
}

/// FR-016, FR-032.
#[test]
fn an_answer_is_audited_with_what_it_was_about() {
    each(|w| {
        w.waits("one");
        w.picks(&w.go_ahead(), None, Some("Leave it")).unwrap();
        let details = w.audit_details();
        let detail = &details.last().unwrap()[0];
        assert_eq!(detail, "answer=leave_it prs=repo#12@h1");
        assert!(w.ends().is_empty(), "Leave it ends no wait");
    });
}

#[test]
fn an_answer_against_a_read_that_cleared_the_trouble_is_refused() {
    each(|w| {
        let (task, _, monitor) = w.waits("one");
        let request = w.go_ahead();
        green(&w, &monitor, "h1");
        let refused = w.picks(&request, None, Some("Go on")).unwrap_err();
        assert_eq!(refused.code, "question_closed");
        assert!(!open(&w.go_aheads()[0].1));
        assert!(w.told(&task).is_empty());
        let told = w.ends();
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["outcome"], "cleared");
    });
}

/// US4, FR-024: a worker is started with the rule of its task, and a change reaches it at work.
// unix-only: the fixtures run `git`, a task socket and the POSIX stand-in CLI.
#[cfg(unix)]
mod at_a_start {
    use micold_e2e::trackers::fake_github;
    use micold_orchestrator::platform::ws::ApiOptions;
    use serde_json::json;

    use crate::access_start::{coordinator_of_a_ready_project, SESSION};
    use crate::structured::{fake_stream_cli, record, starts};
    use crate::ws_clone_token::{daemon_with_room, stand};
    use crate::ws_session_token::{eventually, with_origin};
    use crate::ws_support::{fast, Api};

    const PROJECT: &str = "remote:github.com/max-speed/app";

    #[tokio::test(flavor = "multi_thread")]
    async fn a_task_that_is_off_starts_with_that_rule_and_a_change_is_sent_again() {
        fake_stream_cli();
        let s = stand();
        with_origin(s.home.path(), "https://github.com/max-speed/app.git");
        // A start of a task reads the project's flow there.
        fake_github::seed_repo(&s._dir.path().join("repos"), "max-speed/app");
        let options = ApiOptions {
            github_api: s.forge.base.clone(),
            ..fast()
        };
        let api = Api::start_with_tokens(options, |_, _| {}).await;
        let d = daemon_with_room(&api, &s).await;
        crate::support::keeps_flows(&d.state, s.root.path());
        coordinator_of_a_ready_project(&api, PROJECT).await;
        let mut ws = api.client().await;
        // #3160: the project's rules are the worker's from its start, and a change reaches it.
        let got = ws
            .ask(json!({"id":1,"type":"get_implementation_rules","project":PROJECT}))
            .await;
        let base = got["rules"]["version"].clone();
        let rules = |base: &serde_json::Value, text: &str| json!({"id":2,"type":"set_implementation_rules","project":PROJECT,"text":text,"base":base});
        let saved = ws.ask(rules(&base, "Write the test first.")).await;
        assert_eq!(saved["saved"], true, "{saved}");
        let gateway = d.state.peer_gateway().expect("a linked daemon");
        let call = |tool: &str, args: serde_json::Value| {
            gateway.coordinator_call(SESSION.to_owned(), tool.to_owned(), args.to_string())
        };
        let new = json!({"project": PROJECT, "title": "one", "brief": "go"});
        let made = call("enqueue_task", new).await.unwrap();
        let made: serde_json::Value = serde_json::from_str(&made).unwrap();
        let task = made["id"].as_str().unwrap().to_owned();
        let set = ws.ask(super::set_one(&task, "off")).await;
        assert_eq!(set["type"], "task", "{set}");
        let mut last = Ok(String::new());
        for _ in 0..200 {
            last = call("start_task", json!({ "task": task })).await;
            if !matches!(&last, Err(why) if why.code == "no_capacity") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        last.unwrap();

        let worktrees = s.home.path().join(".claude/worktrees");
        let started = || {
            let all = std::fs::read_dir(&worktrees).ok()?;
            let mut all = all.filter_map(|e| Some(e.ok()?.path()));
            all.find(|at| at.join("argv-record").exists())
        };
        eventually("the worker starts", || started().is_some()).await;
        let at = started().unwrap();
        let argv = record(&at, "argv-record");
        let ask = "do not fix failed checks or merge conflicts of your";
        assert!(argv.contains(ask), "{argv}");
        assert!(argv.contains("Write the test first."), "{argv}");

        // The session runs on; the order sent again carries the new value.
        let held = d.state.task_tokens().held();
        let of_worker = held
            .into_iter()
            .map(|h| h.task_id)
            .find(|id| id.is_location())
            .expect("the worker's location holds the token");
        assert_eq!(d.state.held_fix_rules().of(&of_worker), Some(false));
        let set = ws.ask(super::set_one(&task, "on")).await;
        assert_eq!(set["type"], "task", "{set}");
        eventually("the new rule", || {
            d.state.held_fix_rules().of(&of_worker) == Some(true)
        })
        .await;
        let changed = ws
            .ask(rules(&saved["rules"]["version"], "Then refactor."))
            .await;
        assert_eq!(changed["saved"], true, "{changed}");
        eventually("the new rules", || {
            d.state.held_rules().of(&of_worker).as_deref() == Some("Then refactor.")
        })
        .await;
        assert_eq!(starts(&at), 1);
    }
}
