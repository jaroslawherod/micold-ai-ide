//! Failed checks and merge conflicts that reach the worker by themselves (#3072), on both dialects.

use std::time::Duration;

use micold_core::access::auth::Role;
use micold_core::coordination::pr_monitor::{CheckLink, Ci, Mergeable, PrDetails};
use micold_core::coordination::queue::Enqueue;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore;
use micold_orchestrator::coordination::board::{reported, wall_ms};
use micold_orchestrator::coordination::board_store::Reads;
use micold_orchestrator::coordination::messages::MessageEnv;
use micold_orchestrator::coordination::operations::answer_question;
use micold_orchestrator::coordination::pr_monitors_store::Registered;
use micold_orchestrator::coordination::queue::boot;
use micold_orchestrator::coordination::queue_store::SqlQueueStore;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use super::board::{each, World};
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
        answer_question::by_user(&env, &asked, &request, "jo", Some("go on"), None).unwrap();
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

    let entry = |actor: &str, action: &str, target: &str, detail: &str| {
        let text = [actor, action, target, detail].map(str::to_owned);
        <(String, String, String, String)>::from(text)
    };
    let (owner, operator) = ("client:owner", "client:operator");
    let (of_all, of_one) = ("coordinator.auto_fix_set", "task.auto_fix_set");
    assert_eq!(
        audit(&api).await,
        [
            entry(owner, of_one, &one, "before=default after=on"),
            entry(owner, of_all, &coordinator, "before=on after=off"),
            entry(operator, of_one, &two, "before=default after=off"),
            entry(operator, of_one, &one, "before=on after=default"),
            entry(operator, of_all, &coordinator, "before=off after=on"),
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
