//! The pace of a coordinator (#3247, FR-008, FR-022 to FR-026; US5): two coordinators of one
//! project differ in automatic starts, waiting tasks, reminders and failed attempts, a task has its
//! own limit of failed attempts, and the rows say each value in force with its source.

use std::collections::BTreeSet;

use micold_core::coordination::kanban::KanbanDefaults;
use micold_core::coordination::message::{MessageKind, MessageStore};
use micold_core::coordination::pr_monitor::{Ci, PrState};
use micold_orchestrator::coordination::operations::auto_start::auto_start_next;
use micold_orchestrator::coordination::settings_store::Of;
use micold_orchestrator::workspaces::projects_store::RowChange;
use serde_json::{json, Value};

use super::{coordinators, settings};
use crate::board::{each, World};

/// Room for every task of a test, and no automatic start unless a level says so.
fn roomy() -> KanbanDefaults {
    let mut d = KanbanDefaults::default();
    (d.limits.plan, d.limits.implement) = (10, 10);
    (d.limits.ci, d.limits.review_ship) = (10, 10);
    d.global_cap = 20;
    d
}

/// A world with the coordinators `c1` and `c2`.
fn two(w: &World, rules: KanbanDefaults) {
    coordinators(w, &["c1", "c2"]);
    w.queue.set_kanban(rules);
}

fn set(w: &World, of: Of<'_>, setting: &str, value: &str) {
    settings(&w.db).set(of, setting, Some(value)).unwrap();
}

/// The own rules of `project`.
fn rules(w: &World, project: &str, rules: Value) {
    let change = RowChange {
        kanban: Some(Some(json!({ "rules": rules }).to_string())),
        ..RowChange::default()
    };
    w.projects.update(project, &change).unwrap();
}

fn added(w: &World, coordinator: &str, project: &str, title: &str) -> String {
    let args = json!({"project": project, "title": title, "brief": "go"});
    let made = w.call(coordinator, "enqueue_task", args).unwrap();
    made["id"].as_str().unwrap().to_owned()
}

fn next(w: &World) -> Option<String> {
    let running = ["c1".to_owned(), "c2".to_owned()];
    let pick = auto_start_next(&w.env(), &running).unwrap();
    pick.map(|pick| pick.task)
}

/// Starts what starts by itself, until nothing does; the tasks started.
fn starts_all(w: &World) -> BTreeSet<String> {
    let mut started = BTreeSet::new();
    while let Some(task) = next(w) {
        w.start(&task);
        assert!(started.insert(task), "started twice");
    }
    started
}

fn ids(tasks: &[&String]) -> BTreeSet<String> {
    tasks.iter().map(|t| (*t).clone()).collect()
}

/// The checks of pull request `number` of `task` fail at `head`.
fn fails(w: &World, task: &str, number: u64, head: &str) {
    let monitor = w.report(task, number);
    w.read_at(&monitor, head, "t1", PrState::Open, Ci::Pending);
    w.read_at(&monitor, head, "t1", PrState::Open, Ci::Failing);
}

/// The bodies of the questions to `c1` about the worker `unit`.
fn questions(w: &World, unit: &str) -> Vec<String> {
    let all = w.messages.list("c1").unwrap();
    all.into_iter()
        .filter(|(m, _)| m.message.kind == MessageKind::Question)
        .filter(|(m, _)| m.message.unit.as_deref() == Some(unit))
        .map(|(m, _)| m.message.body)
        .collect()
}

/// US5 1: with room on the board only the tasks of the coordinator with auto-start on start.
#[test]
fn only_the_tasks_of_the_coordinator_with_auto_start_start_by_themselves() {
    each(|w| {
        two(&w, roomy());
        set(&w, Of::Coordinator("c1"), "auto_start", "on");
        set(&w, Of::Coordinator("c2"), "auto_start", "off");
        set(&w, Of::Coordinator("c1"), "max_waiting_in_plan", "5");
        let first = added(&w, "c1", "a", "first");
        added(&w, "c2", "a", "other");
        let second = added(&w, "c1", "a", "second");

        assert_eq!(next(&w).as_deref(), Some(first.as_str()), "in queue order");
        assert_eq!(starts_all(&w), ids(&[&first, &second]));
    });
}

/// US5 2, FR-024: the tasks of every coordinator that wait in PLAN count, against the value of the
/// coordinator of the task that would start.
#[test]
fn each_coordinator_holds_its_own_number_of_waiting_tasks_against_all_that_wait() {
    each(|w| {
        let mut kanban = roomy();
        kanban.limits.implement = 1;
        two(&w, kanban);
        for (coordinator, waiting) in [("c1", "3"), ("c2", "1")] {
            set(&w, Of::Coordinator(coordinator), "auto_start", "on");
            set(
                &w,
                Of::Coordinator(coordinator),
                "max_waiting_in_plan",
                waiting,
            );
        }
        w.planned(&added(&w, "c1", "a", "in implement"));
        for coordinator in ["c1", "c2"] {
            let task = added(&w, coordinator, "a", "waits");
            w.planned(&task);
            assert_eq!(w.phase(&task), "plan");
        }
        added(&w, "c2", "a", "queued");
        let own = added(&w, "c1", "a", "queued");

        assert_eq!(next(&w).as_deref(), Some(own.as_str()), "2 wait, 3 allowed");
        set(&w, Of::Coordinator("c1"), "max_waiting_in_plan", "2");
        assert_eq!(next(&w), None, "2 wait, 2 allowed");
    });
}

/// US5 3, FR-023: without a value the project's holds, per project.
#[test]
fn a_coordinator_without_a_value_starts_only_where_the_project_says_so() {
    each(|w| {
        two(&w, roomy());
        rules(&w, "a", json!({"auto_start": true}));
        set(&w, Of::Coordinator("c2"), "auto_start", "on");
        added(&w, "c1", "b", "stays");
        let in_a = added(&w, "c1", "a", "starts");
        let own = added(&w, "c2", "b", "starts too");

        assert_eq!(starts_all(&w), ids(&[&in_a, &own]));
    });
}

/// US5 4: a fast-path task enters IMPLEMENT, and the limit of waiting tasks does not hold it.
#[test]
fn a_fast_path_task_starts_although_the_limit_of_waiting_tasks_is_reached() {
    each(|w| {
        let mut kanban = roomy();
        kanban.limits.implement = 1;
        two(&w, kanban.clone());
        set(&w, Of::Coordinator("c1"), "auto_start", "on");
        set(&w, Of::Coordinator("c1"), "max_waiting_in_plan", "1");
        w.planned(&added(&w, "c1", "a", "in implement"));
        let waiting = added(&w, "c1", "a", "waits");
        w.planned(&waiting);
        assert_eq!(w.phase(&waiting), "plan");
        let queued = added(&w, "c1", "a", "queued");
        // IMPLEMENT gets room, and the board has not yet run to move the one that waits.
        kanban.limits.implement = 3;
        w.queue.set_kanban(kanban);
        assert_eq!(next(&w), None, "1 waits, 1 allowed");

        let update =
            sqlx::query("UPDATE queue_tasks SET fast_path = 1 WHERE id = $1").bind(&queued);
        w.db.block_on(async { update.execute(w.db.pool()).await.map(drop) })
            .unwrap()
            .unwrap();
        assert_eq!(next(&w).as_deref(), Some(queued.as_str()));
    });
}

/// US5 5, FR-022: a task with a limit of 1 asks at its first failure, another one of the
/// coordinator at the third, although the project says 5.
#[test]
fn a_task_and_its_coordinator_limit_the_failed_attempts() {
    each(|w| {
        two(&w, roomy());
        rules(&w, "a", json!({"max_ci_bounces": 5}));
        set(&w, Of::Coordinator("c1"), "max_ci_bounces", "3");
        let strict = added(&w, "c1", "a", "one attempt");
        let other = added(&w, "c1", "a", "three attempts");
        set(&w, Of::Task(&strict), "max_ci_bounces", "1");

        let unit = w.planned(&strict);
        fails(&w, &strict, 12, "h1");
        assert_eq!(w.blocks(&strict), ["bounce_limit"], "asked at once");
        assert_eq!(questions(&w, &unit).len(), 1);

        let unit = w.planned(&other);
        for (head, asked) in [("h1", 0), ("h2", 0), ("h3", 1)] {
            fails(&w, &other, 13, head);
            assert_eq!(questions(&w, &unit).len(), asked, "{head}");
        }
        assert_eq!(w.blocks(&other), ["bounce_limit"]);
        let session = format!("s-{other}");
        let told = w.bodies("returned", Some(&session));
        assert_eq!(told[0]["max_ci_bounces"], 3, "{told:?}");
    });
}

/// FR-022: a limit above the project's holds, and the question lists every failure.
#[test]
fn a_task_limit_above_the_projects_keeps_every_failure_for_the_question() {
    each(|w| {
        two(&w, roomy());
        let task = added(&w, "c1", "a", "five attempts");
        set(&w, Of::Task(&task), "max_ci_bounces", "5");
        let unit = w.planned(&task);
        let heads = ["h1", "h2", "h3", "h4", "h5"];
        for head in heads {
            assert_eq!(questions(&w, &unit).len(), 0, "before {head}");
            fails(&w, &task, 12, head);
        }

        let asked = questions(&w, &unit);
        let [question] = asked.as_slice() else {
            panic!("one question: {asked:?}");
        };
        for head in heads {
            assert!(question.contains(head), "{head}: {question}");
        }
        assert_eq!(w.queue.get(&task).unwrap().unwrap().failure_log.len(), 5);
        let session = format!("s-{task}");
        let told = w.bodies("returned", Some(&session));
        assert_eq!(told[0]["max_ci_bounces"], 5, "{told:?}");
    });
}

/// Edge case "a lower limit": the user is asked at the next failure, not at once, and the count of
/// failed attempts stays.
#[test]
fn a_lower_limit_asks_at_the_next_failure() {
    each(|w| {
        two(&w, roomy());
        let task = added(&w, "c1", "a", "one");
        let unit = w.planned(&task);
        fails(&w, &task, 12, "h1");

        set(&w, Of::Coordinator("c1"), "max_ci_bounces", "1");
        w.advance();
        assert_eq!(questions(&w, &unit).len(), 0, "not at once");
        assert_eq!(w.queue.get(&task).unwrap().unwrap().bounces, 1);

        fails(&w, &task, 12, "h2");
        assert_eq!(w.blocks(&task), ["bounce_limit"]);
        assert_eq!(questions(&w, &unit).len(), 1);
        assert_eq!(w.queue.get(&task).unwrap().unwrap().bounces, 2);
    });
}

/// US5 6, FR-025: the reminder comes after the hours of the task's coordinator.
#[test]
fn each_coordinator_is_reminded_after_its_own_hours() {
    each(|mut w| {
        two(&w, roomy());
        set(&w, Of::Coordinator("c1"), "review_reminder_hours", "4");
        w.reviewed(added(&w, "c1", "a", "one"), 12);
        w.reviewed(added(&w, "c2", "a", "two"), 13);
        let reminded = |w: &World| {
            ["c1", "c2"].map(|c| {
                let all = w.messages.list(c).unwrap();
                all.into_iter()
                    .filter(|(m, _)| m.message.event_type.as_deref() == Some("review_waiting"))
                    .count()
            })
        };

        w.now += 4 * 3600;
        w.advance();
        assert_eq!(reminded(&w), [1, 0]);
        w.now += 20 * 3600;
        w.advance();
        assert_eq!(reminded(&w), [1, 1], "the other one at the project's 24");
    });
}

/// FR-008: `list_queue` says the four values in force with their sources; the rules of a board stay
/// the project's own.
#[test]
fn list_queue_shows_the_pace_in_force_and_keeps_the_projects_rules() {
    each(|w| {
        two(&w, roomy());
        rules(&w, "a", json!({"max_ci_bounces": 5}));
        let task = added(&w, "c1", "a", "one");
        set(&w, Of::Coordinator("c1"), "auto_start", "on");
        set(&w, Of::Coordinator("c1"), "max_waiting_in_plan", "2");

        let listed = w.call("c1", "list_queue", json!({})).unwrap();
        let of = |list: &str, key: &str, value: &str| {
            let rows = listed[list].as_array().unwrap();
            let row = rows.iter().find(|r| r[key] == value);
            row.unwrap_or_else(|| panic!("{value}: {listed}")).clone()
        };
        let board = of("boards", "project", "a");
        let value =
            |in_force: Value, source: Value| json!({"in_force": in_force, "source": source});
        let project = json!({"level": "project", "id": "a"});
        let own = json!({"level": "coordinator"});
        let installation = json!({"level": "installation"});
        let shown = &board["settings"];
        assert_eq!(shown["max_ci_bounces"], value(json!(5), project.clone()));
        assert_eq!(shown["auto_start"], value(json!(true), own.clone()));
        assert_eq!(shown["max_waiting_in_plan"], value(json!(2), own));
        assert_eq!(
            shown["review_reminder_hours"],
            value(json!(24), installation)
        );
        assert_eq!(
            of("tasks", "id", &task)["settings"]["max_ci_bounces"],
            value(json!(5), project)
        );
        assert_eq!(board["rules"]["max_ci_bounces"], 5);
        assert_eq!(board["rules"]["auto_start"], false);
        assert_eq!(board["rules"]["max_waiting_in_plan"], 1);
    });
}

/// The requests and the client's rows.
mod rows {
    use super::*;
    use crate::settings::requests::{ask, rig, tasks, Rig, A, B};
    use crate::ws_coordinators::{create, made};
    use crate::ws_support::Ws;

    const PACE: [&str; 4] = [
        "max_ci_bounces",
        "auto_start",
        "max_waiting_in_plan",
        "review_reminder_hours",
    ];

    fn change(of: &str, id: &str, setting: &str, value: Option<Value>) -> Value {
        let mut request = json!({"type": format!("set_{of}_setting"), "setting": setting});
        request[of] = json!(id);
        if let Some(value) = value {
            request["value"] = value;
        }
        request
    }

    /// The settings of the coordinator or task row in `reply`.
    fn settings_of<'a>(reply: &'a Value, row: &str) -> &'a Value {
        assert_eq!(reply["type"], row, "{reply}");
        &reply[row]["settings"]
    }

    fn by_project(project: &str, in_force: Value, source: Value) -> Value {
        json!({"project": project, "in_force": in_force, "source": source})
    }

    async fn snapshot(ws: &mut Ws) -> Value {
        ask(ws, json!({"type": "subscribe"})).await["snapshot"].clone()
    }

    fn found<'a>(snapshot: &'a Value, list: &str, key: &str, value: &str) -> &'a Value {
        let rows = snapshot[list].as_array();
        let row = rows.and_then(|rows| rows.iter().find(|r| r[key] == value));
        row.unwrap_or_else(|| panic!("no {value} in {list}: {snapshot}"))
    }

    /// The rig, with the rules of project `A`, and the tasks `t1` and `ended` of its coordinator.
    async fn with_a_task() -> Rig {
        let mut r = rig().await;
        let rules = json!({"type": "update_project", "project": A,
            "patch": {"kanban": {"rules": {"max_ci_bounces": 5}}}});
        let saved = ask(&mut r.owner, rules).await;
        assert_eq!(saved["type"], "project_registry", "{saved}");
        let data = r.api.orchestrator.dir.path().to_owned();
        tasks(&data, &r.coordinator, &["t1", "ended"], &[]).await;
        r
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_rows_carry_the_four_values_with_their_sources() {
        let mut r = with_a_task().await;
        let c = r.coordinator.clone();
        let other = made(&ask(&mut r.owner, create(0, "web", &[A, B])).await).to_owned();
        let project = json!({"level": "project", "id": A});
        let installation = json!({"level": "installation"});
        let own = json!({"level": "coordinator"});

        let before = snapshot(&mut r.operator).await;
        let row = &found(&before, "coordinators", "id", &other)["settings"];
        assert_eq!(
            row["max_ci_bounces"],
            json!({"projects": [by_project(A, json!(5), project.clone()),
                by_project(B, json!(3), installation.clone())]})
        );
        assert_eq!(
            row["auto_start"],
            json!({"projects": [by_project(A, json!(false), installation.clone()),
                by_project(B, json!(false), installation)]})
        );

        let values = [
            (json!(4), json!(4)),
            (json!("on"), json!(true)),
            (json!(2), json!(2)),
            (json!(6), json!(6)),
        ];
        let mut reply = Value::Null;
        for (setting, (sent, _)) in PACE.iter().zip(&values) {
            let request = change("coordinator", &c, setting, Some(sent.clone()));
            reply = ask(&mut r.operator, request).await;
        }
        let row = settings_of(&reply, "coordinator");
        for (setting, (_, read)) in PACE.iter().zip(&values) {
            let projects = json!([by_project(A, read.clone(), own.clone())]);
            assert_eq!(
                row[setting],
                json!({"value": read, "projects": projects}),
                "{setting}"
            );
        }

        // The feed may be behind the last reply by one pass.
        let mut after = Value::Null;
        for _ in 0..200 {
            after = snapshot(&mut r.operator).await;
            let board = found(&after, "project_boards", "project", A);
            if !board["overridden_by"]["review_reminder_hours"].is_null() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let board = found(&after, "project_boards", "project", A);
        for setting in PACE {
            assert_eq!(
                board["overridden_by"][setting],
                json!([{"id": c, "name": "api"}]),
                "{setting}: {board}"
            );
        }
        assert_eq!(board["rules"]["max_ci_bounces"], 5, "the project's own");
        assert_eq!(board["rules"]["auto_start"], false, "the project's own");
        let task = &found(&after, "tasks", "id", "t1")["settings"]["max_ci_bounces"];
        let of_coordinator = json!({"in_force": 4, "source": own});
        assert_eq!(
            *task,
            json!({"in_force": 4, "source": own, "default": of_coordinator})
        );
        let ended = found(&after, "tasks", "id", "ended");
        assert_eq!(ended["settings"], Value::Null, "{ended}");

        let chosen = change("task", "t1", "max_ci_bounces", Some(json!(7)));
        let reply = ask(&mut r.operator, chosen).await;
        assert_eq!(
            settings_of(&reply, "task")["max_ci_bounces"],
            json!({"choice": 7, "in_force": 7, "source": {"level": "task"},
                "default": of_coordinator})
        );
        let removed = change("task", "t1", "max_ci_bounces", None);
        let reply = ask(&mut r.operator, removed).await;
        assert_eq!(settings_of(&reply, "task")["max_ci_bounces"]["in_force"], 4);
        let removed = change("coordinator", &c, "max_ci_bounces", None);
        let reply = ask(&mut r.operator, removed).await;
        assert_eq!(
            settings_of(&reply, "coordinator")["max_ci_bounces"],
            json!({"projects": [by_project(A, json!(5), project)]})
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_value_outside_its_range_is_refused() {
        let mut r = with_a_task().await;
        let c = r.coordinator.clone();
        let outside = [
            ("coordinator", c.as_str(), "max_ci_bounces", json!(21)),
            ("coordinator", c.as_str(), "max_waiting_in_plan", json!(0)),
            (
                "coordinator",
                c.as_str(),
                "review_reminder_hours",
                json!(721),
            ),
            ("coordinator", c.as_str(), "auto_start", json!("sometimes")),
            ("task", "t1", "max_ci_bounces", json!(0)),
        ];
        for (of, id, setting, value) in outside {
            let reply = ask(&mut r.operator, change(of, id, setting, Some(value))).await;
            assert_eq!(reply["type"], "invalid_setting", "{setting}: {reply}");
            assert_eq!(reply["setting"], setting, "{reply}");
        }
    }

    /// SC-006: the change reaches the rows at once, without another event on the board.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_change_is_pushed_at_once() {
        let mut r = with_a_task().await;
        let c = r.coordinator.clone();
        snapshot(&mut r.operator).await;
        let changed = change("coordinator", &c, "max_ci_bounces", Some(json!(2)));
        let reply = ask(&mut r.owner, changed).await;
        assert_eq!(reply["type"], "coordinator", "{reply}");

        let wait = async {
            loop {
                let message = r.operator.next().await;
                for change in message["changes"].as_array().into_iter().flatten() {
                    let row = &change["entity"]["value"];
                    if row["id"] == "t1" && row["settings"]["max_ci_bounces"]["in_force"] == 2 {
                        return;
                    }
                }
            }
        };
        let waited = tokio::time::timeout(std::time::Duration::from_secs(20), wait).await;
        assert!(waited.is_ok(), "no row of t1 with the new limit");
    }
}
