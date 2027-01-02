//! The board service over the stores (#2814 M1, T006, T007): starts and their refusals, moves by
//! plan, report and checks, marks, endings, what is told and told once, the plan's comment, on both
//! dialects where the store decides.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use micold_core::coordination::board::{
    BlockCause, Full, HostNeed, ItemState, Outside, Phase, Pool, Rooms, Slot,
};
use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::coordination::kanban::KanbanDefaults;
use micold_core::coordination::message::{
    AnsweredBy, Insert, MessageKind, MessageState, MessageStore, NewMessage, Outcome, PrRef,
    StatePatch, StoredMessage,
};
use micold_core::coordination::pr_monitor::{
    CheckLink, Ci, CiReason, Mergeable, PrDetails, PrRead, PrState, Review, ReviewLink,
};
use micold_core::coordination::unit::{CoordinatorId, NewUnit, StoredUnit, UnitId, UnitState};
use micold_core::coordination::worker_place::PodAt;
use micold_core::coordination::worker_pod::{Accepted, WorkerRecord, WorkerState};
use micold_core::fleet::facts::DaemonFacts;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::{MemoryUnitStore, StoreError, UnitStore};
use micold_core::platform::client_api::flow_refusal::FlowUnread;
use micold_core::platform::client_api::messages::{FirstRoom, RoomKind};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::trackers::github::GithubRepo;
use micold_daemon::trackers::github_http::{GhRest, NoAnswer};
use micold_orchestrator::coordination::board::{
    advance, check_report, plan_invalid, record_plan, report_answer, reported, returned_before,
    task_state, tell_missed, wall_ms, PlanOf, Projects,
};
use micold_orchestrator::coordination::board_store::{DaemonLooks, DuePlan, Loaded, Reads};
use micold_orchestrator::coordination::coordinator_runtime_store::{
    RuntimeRow, SqlCoordinatorRuntimeStore,
};
use micold_orchestrator::coordination::flow_source::Repository;
use micold_orchestrator::coordination::holds::{self, OrderedBy};
use micold_orchestrator::coordination::host_room::{Look, Machine};
use micold_orchestrator::coordination::messages::{
    serve as serve_message, settle_ended, Caller, MessageEnv,
};
use micold_orchestrator::coordination::messages_store::SqlMessageStore;
use micold_orchestrator::coordination::operations::auto_start::{
    auto_start_next, first_start_next, tell_auto_start,
};
use micold_orchestrator::coordination::operations::start_task::{admit, link_start};
use micold_orchestrator::coordination::operations::{
    answer_question, cancel_task, clear_task_first, hold_task, remove_dependency, report_not_ready,
    resume_task, run_task_first, watch_pr, Asker,
};
use micold_orchestrator::coordination::outbox::Outbox;
use micold_orchestrator::coordination::plan_comment::{marker, post_due, Target};
use micold_orchestrator::coordination::pr_monitors_store::{Registered, SqlPrStore};
use micold_orchestrator::coordination::pr_watch::{apply_read, PrEnv, ProjectRepos};
use micold_orchestrator::coordination::queue::{
    boot, close_coordinator, emit_capacity_free, kept_host_room, next_branch, serve, settle,
    task_row, QueueEnv,
};
use micold_orchestrator::coordination::queue_store::{SqlQueueStore, StoredTask};
use micold_orchestrator::coordination::task_flows_store::FixedFlow;
use micold_orchestrator::coordination::units_store::SqlUnitStore;
use micold_orchestrator::coordination::worker_pods_store::{Cluster, Inserted, SqlWorkerPodStore};
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::workspaces::projects_store::SqlProjectStore;
use serde_json::{json, Value};

use super::store_support::{dialect_handles, text_rows};
use super::support::claim;

pub(super) struct World {
    pub(super) db: Arc<StoreHandle>,
    pub(super) queue: SqlQueueStore,
    pub(super) messages: SqlMessageStore,
    pub(super) prs: SqlPrStore,
    pub(super) projects: SqlProjectStore,
    pub(super) units: Arc<MemoryUnitStore>,
    pub(super) outbox: Outbox,
    pub(super) posting: Mutex<()>,
    pub(super) now: i64,
}

pub(super) fn on(handle: &Arc<StoreHandle>, units: Arc<MemoryUnitStore>) -> World {
    World {
        db: handle.clone(),
        queue: SqlQueueStore::new(handle.clone(), TenantId::default()),
        messages: SqlMessageStore::new(handle.clone(), TenantId::default()),
        prs: SqlPrStore::new(handle.clone(), TenantId::default()),
        projects: SqlProjectStore::new(handle.clone(), TenantId::default()),
        units,
        outbox: Outbox::default(),
        posting: Mutex::default(),
        now: 1_000,
    }
}

/// Runs `case` in an empty world on each dialect.
pub(super) fn each(case: impl Fn(World)) {
    for (_, handle, _keep) in dialect_handles() {
        case(on(&handle, Arc::default()));
    }
}

fn limits(plan: u32, implement: u32, ci: u32, review_ship: u32) -> KanbanDefaults {
    let mut d = KanbanDefaults::default();
    (d.limits.plan, d.limits.implement) = (plan, implement);
    (d.limits.ci, d.limits.review_ship) = (ci, review_ship);
    d
}

/// The time of a report made now: later than any read before it, which would count as made for it.
pub(super) fn report_ms() -> i64 {
    let before = wall_ms();
    loop {
        let now = wall_ms();
        if now > before {
            return now;
        }
        std::thread::yield_now();
    }
}

impl World {
    pub(super) fn env(&self) -> QueueEnv<'_> {
        QueueEnv {
            queue: &self.queue,
            messages: &self.messages,
            units: &*self.units,
            outbox: &self.outbox,
            now: self.now,
            yields_to: None,
        }
    }

    pub(super) fn call(&self, coordinator: &str, tool: &str, args: Value) -> Result<Value, String> {
        serve(
            &self.env(),
            coordinator,
            &["a".to_owned(), "b".to_owned()],
            &|p| Some(p.to_owned()),
            &|_| vec!["repo".to_owned()],
            tool,
            &args.to_string(),
        )
        .map(|(v, _)| v)
        .map_err(|e| e.code)
    }

    pub(super) fn add(&self, project: &str, title: &str, after: Option<&str>) -> String {
        let args = json!({"project": project, "title": title, "brief": "go", "after": after,
            "issue": {"number": 7}});
        let made = self.call("c1", "enqueue_task", args).unwrap();
        made["id"].as_str().unwrap().to_owned()
    }

    /// Starts `task` with its unit; the unit's id.
    pub(super) fn start(&self, task: &str) -> String {
        let stored = self.queue.get(task).unwrap().unwrap();
        let branch = next_branch(&stored, &self.units.units().unwrap());
        let t = stored.task;
        claim(
            &self.env(),
            &t.coordinator,
            std::slice::from_ref(&t.project),
            task,
            false,
        )
        .unwrap();
        let unit = NewUnit::new(&t.project, branch, "d1")
            .unwrap()
            .for_coordinator(CoordinatorId::new(&t.coordinator))
            .with_session(format!("s-{task}"));
        let unit = self.units.start_unit(unit).unwrap();
        self.queue.link_unit(task, unit.record.id.as_str()).unwrap();
        unit.record.id.as_str().to_owned()
    }

    pub(super) fn planned(&self, task: &str) -> String {
        let unit = self.start(task);
        record_plan(&self.env(), &unit, "first this, then that").unwrap();
        unit
    }

    /// Reports pull request `number` of the worker of `task`.
    pub(super) fn report(&self, task: &str, number: u64) -> String {
        let t = self.queue.get(task).unwrap().unwrap();
        let unit = t.unit.unwrap();
        let registered = self
            .prs
            .register(
                &t.task.coordinator,
                &t.task.project,
                "repo",
                number,
                Some(&unit),
                self.now,
            )
            .unwrap();
        let Registered::Monitor(m) = registered else {
            panic!("watched elsewhere");
        };
        reported(&self.env(), &unit, report_ms()).unwrap();
        m.id
    }

    pub(super) fn read(&self, monitor: &str, state: PrState, ci: Ci) {
        self.read_at(monitor, "h1", "", state, ci);
    }

    /// Reads the pull request at `head`, whose newest check started at `started`.
    pub(super) fn read_at(&self, monitor: &str, head: &str, started: &str, state: PrState, ci: Ci) {
        let m = self.prs.get(monitor).unwrap().unwrap();
        let failing = ci == Ci::Failing;
        let checks: Vec<CheckLink> = failing
            .then(|| CheckLink {
                name: "build".to_owned(),
                url: Some("https://ci/1".to_owned()),
            })
            .into_iter()
            .collect();
        let read = PrRead::Read {
            state,
            ci,
            failing_checks: checks.iter().map(|c| c.name.clone()).collect(),
            review: Review::None,
            head: Some(head.to_owned()),
            branch: None,
            url: None,
            details: Box::new(PrDetails {
                checks,
                checks_key: started.to_owned(),
                merge_state: "clean".to_owned(),
                ..PrDetails::default()
            }),
        };
        let env = PrEnv {
            prs: &self.prs,
            messages: &self.messages,
            units: &*self.units,
            now: self.now,
            facts: &micold_orchestrator::coordination::operations::judge_report::NoFacts,
        };
        apply_read(&env, &m, &read).unwrap();
        self.advance();
    }

    pub(super) fn advance(&self) {
        advance(&self.env(), &Projects::default()).unwrap();
    }

    fn row(&self, task: &str) -> Value {
        let listed = self.call("c1", "list_queue", json!({})).unwrap();
        let rows = listed["tasks"].as_array().unwrap();
        rows.iter().find(|t| t["id"] == *task).unwrap().clone()
    }

    pub(super) fn phase(&self, task: &str) -> String {
        self.queue
            .get(task)
            .unwrap()
            .unwrap()
            .phase_text()
            .to_owned()
    }

    pub(super) fn events(&self, kind: &str) -> Vec<(Option<String>, String)> {
        let all = self.messages.list("c1").unwrap();
        all.into_iter()
            .filter(|(m, _)| m.message.event_type.as_deref() == Some(kind))
            .map(|(m, _)| (m.message.to_session, m.message.request_id))
            .collect()
    }

    pub(super) fn message(
        &self,
        kind: MessageKind,
        unit: &str,
        outcome: Option<Outcome>,
        prs: Vec<PrRef>,
    ) {
        let message = NewMessage {
            coordinator: "c1".to_owned(),
            kind,
            from_session: "s".to_owned(),
            to_session: None,
            unit: Some(unit.to_owned()),
            request_id: uuid::Uuid::new_v4().to_string(),
            reply_to: None,
            subject: "s".to_owned(),
            body: "b".to_owned(),
            options: vec![],
            outcome,
            prs,
            event_type: None,
        };
        self.messages.insert(message, self.now).unwrap();
    }
}

#[test]
fn a_start_into_a_full_phase_names_it_and_the_item_stays_in_todo() {
    each(|w| {
        w.queue.set_kanban(limits(1, 2, 6, 10));
        let (first, second) = (w.add("a", "one", None), w.add("a", "two", None));
        w.start(&first);
        let selection = ["a".to_owned()];
        let refused = claim(&w.env(), "c1", &selection, &second, false).unwrap_err();
        assert_eq!(refused.code, "no_capacity");
        let full = Full::Phase {
            phase: Phase::Plan,
            count: 1,
            limit: 1,
        };
        assert_eq!(Full::read(&refused.message), Some(full));
        assert_eq!(w.phase(&second), "todo");
        // Another project, and a fast-path item of this one, have room.
        let other = w.add("b", "other", None);
        w.start(&other);
        claim(&w.env(), "c1", &selection, &second, true).unwrap();
        assert_eq!(w.phase(&second), "implement");
        assert_eq!(w.row(&second)["fast_path"], true);
    });
}

#[test]
fn list_queue_shows_the_auto_start_rules_with_their_defaults() {
    each(|w| {
        w.add("a", "one", None);
        let listed = w.call("c1", "list_queue", json!({})).unwrap();
        let rules = &listed["boards"][0]["rules"];
        assert_eq!(rules["auto_start"], json!(false));
        assert_eq!(rules["max_waiting_in_plan"], json!(1));
    });
}

fn auto(plan_wait: u32) -> KanbanDefaults {
    let mut d = KanbanDefaults::default();
    (d.limits.auto_start, d.limits.max_waiting_in_plan) = (true, plan_wait);
    d
}

fn running() -> Vec<String> {
    vec!["c1".to_owned()]
}

fn next(w: &World) -> Option<String> {
    auto_start_next(&w.env(), &running())
        .unwrap()
        .map(|p| p.task)
}

#[test]
fn auto_start_picks_in_queue_order_and_starts_nothing_while_off() {
    each(|w| {
        let (first, second) = (w.add("a", "one", None), w.add("a", "two", None));
        assert_eq!(next(&w), None, "off by default");
        w.queue.set_kanban(auto(3));
        assert_eq!(next(&w).as_deref(), Some(first.as_str()));
        assert_eq!(
            auto_start_next(&w.env(), &[]).unwrap(),
            None,
            "no coordinator runs"
        );
        w.start(&first);
        assert_eq!(
            next(&w).as_deref(),
            Some(second.as_str()),
            "the board is read again"
        );
    });
}

/// #3546: what the client shows once a project takes its own value back.
#[test]
fn the_board_carries_the_global_default_of_auto_start() {
    each(|w| {
        let global = || w.queue.board(&[]).unwrap().auto_start_default;
        assert!(!global(), "off by default");
        w.queue.set_kanban(auto(1));
        assert!(global());
    });
}

#[test]
fn auto_start_stops_at_the_wait_cap_and_at_a_full_phase() {
    each(|w| {
        let mut rules = auto(1);
        rules.limits.plan = 1;
        w.queue.set_kanban(rules);
        let (first, _second) = (w.add("a", "one", None), w.add("a", "two", None));
        w.start(&first);
        assert_eq!(next(&w), None, "PLAN is full");
    });
}

#[test]
fn a_failed_auto_start_tells_once_holds_the_task_and_start_or_reorder_release_it() {
    each(|w| {
        w.queue.set_kanban(auto(3));
        let task = w.add("a", "one", None);
        let stored = w.queue.get(&task).unwrap().unwrap();
        let refused = CoordinatorCallError::new("internal", "no daemon took it");
        for _ in 0..2 {
            tell_auto_start(&w.env(), &stored, Err(&refused)).unwrap();
        }
        assert_eq!(w.events("auto_start_failed").len(), 1, "once per attempt");
        assert!(w.queue.get(&task).unwrap().unwrap().held);
        assert_eq!(next(&w), None, "not tried again");
        w.call("c1", "reorder_task", json!({"task": task, "position": 0}))
            .unwrap();
        assert!(
            !w.queue.get(&task).unwrap().unwrap().held,
            "a reorder releases it"
        );
        assert_eq!(next(&w).as_deref(), Some(task.as_str()));
        tell_auto_start(&w.env(), &stored, Err(&refused)).unwrap();
        let sel = ["a".to_owned()];
        let mut judge = |_: &str| Ok(FixedFlow::of_a_test());
        admit(&w.env(), "c1", &sel, &task, false, &mut judge).unwrap();
        assert!(
            !w.queue.get(&task).unwrap().unwrap().held,
            "start_task releases it"
        );
    });
}

#[test]
fn an_auto_start_is_told_once_per_start() {
    each(|w| {
        w.queue.set_kanban(auto(3));
        let task = w.add("a", "one", None);
        let stored = w.queue.get(&task).unwrap().unwrap();
        for _ in 0..2 {
            tell_auto_start(&w.env(), &stored, Ok("unit-1")).unwrap();
        }
        assert_eq!(w.events("auto_started").len(), 1);
    });
}

/// #3060 FR-013: a task that was not ready starts again in the same attempt, with another worker.
#[test]
fn an_auto_start_after_a_task_was_not_ready_is_told_too() {
    each(|w| {
        w.queue.set_kanban(auto(3));
        let task = w.add("a", "one", None);
        let auto_starts = || {
            assert_eq!(next(&w).as_deref(), Some(&*task));
            let unit = w.start(&task);
            tell_auto_start(&w.env(), &w.stored(&task), Ok(&unit)).unwrap();
            unit
        };
        let first = auto_starts();
        let units = w.units.units().unwrap();
        let worker = units.iter().find(|u| u.record.id.as_str() == first);
        let missing = vec!["a goal".to_owned()];
        report_not_ready::run(&w.env(), worker.unwrap(), missing).unwrap();
        // The units of this world are not in its database.
        w.units
            .set_state(&UnitId::new(&*first), UnitState::Done)
            .unwrap();
        assert_eq!(next(&w), None, "it waits for its coordinator");
        let moved = json!({"task": task, "position": 0});
        w.call("c1", "reorder_task", moved).unwrap();
        let second = auto_starts();
        let told = w.bodies("auto_started", None);
        let told: Vec<_> = told.iter().map(|body| body["unit"].clone()).collect();
        assert_eq!(told, [json!(first), json!(second)]);
    });
}

#[test]
fn the_global_cap_holds_over_projects() {
    each(|w| {
        w.queue.set_kanban(KanbanDefaults {
            global_cap: 1,
            ..Default::default()
        });
        let (first, second) = (w.add("a", "one", None), w.add("b", "two", None));
        w.start(&first);
        let refused = claim(&w.env(), "c1", &["b".to_owned()], &second, false).unwrap_err();
        let full = Full::GlobalCap { count: 1, limit: 1 };
        assert_eq!(Full::read(&refused.message), Some(full));
    });
}

#[test]
fn two_starts_at_once_for_the_last_place_give_one_start_and_one_refusal() {
    for (dialect, handle, _keep) in dialect_handles() {
        let w = on(&handle, Arc::default());
        w.queue.set_kanban(limits(1, 2, 6, 10));
        let tasks = [w.add("a", "one", None), w.add("a", "two", None)];
        let gate = std::sync::Barrier::new(2);
        let won: Vec<bool> = std::thread::scope(|s| {
            let runs: Vec<_> = tasks
                .iter()
                .map(|task| {
                    let (gate, w) = (&gate, on(&handle, w.units.clone()));
                    s.spawn(move || {
                        w.queue.set_kanban(limits(1, 2, 6, 10));
                        gate.wait();
                        claim(&w.env(), "c1", &["a".to_owned()], task, false).is_ok()
                    })
                })
                .collect();
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        });
        assert_eq!(won.iter().filter(|w| **w).count(), 1, "{dialect}: {won:?}");
    }
}

#[test]
fn an_item_goes_through_every_phase_to_done_and_each_move_is_kept() {
    each(|w| {
        let task = w.add("a", "one", None);
        let unit = w.start(&task);
        assert_eq!(w.phase(&task), "plan");
        assert_eq!(
            check_report(&w.env(), &unit).unwrap_err().code,
            "wrong_phase"
        );
        let (answer, _) = record_plan(&w.env(), &unit, "first this, then that").unwrap();
        assert_eq!(answer["phase"], "implement");
        check_report(&w.env(), &unit).unwrap();
        assert_eq!(
            record_plan(&w.env(), &unit, "again").unwrap_err().code,
            "wrong_phase"
        );
        let monitor = w.report(&task, 12);
        assert_eq!(w.phase(&task), "ci");
        assert_eq!(w.row(&task)["waiting"]["cause"], "checks");
        w.read(&monitor, PrState::Open, Ci::Passing);
        assert_eq!(w.phase(&task), "review_ship");
        w.read(&monitor, PrState::Merged, Ci::Passing);
        assert_eq!(w.phase(&task), "handoff");
        for (phase, entered) in [(Phase::Implement, 0), (Phase::ReviewShip, 0)] {
            assert_eq!(w.queue.entered(phase).unwrap().len(), entered, "it left");
        }
        let version = w.queue.get(&task).unwrap().unwrap().task.version;
        w.advance();
        assert_eq!(
            w.queue.get(&task).unwrap().unwrap().task.version,
            version,
            "the same facts again change nothing"
        );
        let moves = text_rows(
            &w.db,
            "SELECT task_id, from_phase, to_phase, cause, CAST(at AS TEXT) AS at \
             FROM board_moves ORDER BY seq",
        );
        let path = [
            ("todo", "plan", "started"),
            ("plan", "implement", "planned"),
            ("implement", "ci", "reported"),
            ("ci", "review_ship", "green"),
            ("review_ship", "handoff", "merged"),
        ];
        let path =
            path.map(|(from, to, cause)| [&*task, from, to, cause, "1000"].map(str::to_owned));
        assert_eq!(moves, path);
    });
}

/// #3141: a move's time in milliseconds, which dates a request's part.
#[test]
fn a_move_keeps_its_time_in_milliseconds() {
    each(|w| {
        let task = w.add("a", "one", None);
        let before = wall_ms();
        w.start(&task);
        let after = wall_ms();
        let times = text_rows(&w.db, "SELECT CAST(at_ms AS TEXT) FROM board_moves");
        assert!(!times.is_empty());
        for row in times {
            let at: i64 = row[0].parse().unwrap();
            assert!(
                (before..=after).contains(&at),
                "{before} <= {at} <= {after}"
            );
        }
    });
}

/// #2967: a merge read while the item is in CI, its checks never seen green, ends it.
#[test]
fn a_merge_read_in_ci_ends_the_item_and_it_waits_for_nothing() {
    each(|w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let monitor = w.report(&task, 12);
        assert_eq!(w.phase(&task), "ci");
        w.read(&monitor, PrState::Merged, Ci::Pending);
        assert_eq!(w.phase(&task), "handoff");
        assert_eq!(w.row(&task)["waiting"], Value::Null);
    });
}

#[test]
fn a_result_read_before_the_report_moves_nothing() {
    each(|w| {
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        let monitor = w.report(&task, 12);
        w.read(&monitor, PrState::Open, Ci::Pending);
        // New work is reported after the last read, which said green.
        w.prs
            .save(
                &monitor,
                w.prs.get(&monitor).unwrap().unwrap().version,
                &{
                    let mut r = w.prs.get(&monitor).unwrap().unwrap().record;
                    r.ci = Ci::Passing;
                    r
                },
                true,
                w.now,
                None,
            )
            .unwrap();
        reported(&w.env(), &unit, wall_ms() + 60_000).unwrap();
        w.advance();
        assert_eq!(w.phase(&task), "ci");
    });
}

#[test]
fn an_open_question_holds_a_planned_item_and_full_implement_tells_the_worker_later() {
    each(|w| {
        w.queue.set_kanban(limits(3, 1, 6, 10));
        let (first, second) = (w.add("a", "one", None), w.add("a", "two", None));
        let unit = w.start(&first);
        w.message(MessageKind::Question, &unit, None, vec![]);
        let (answer, _) = record_plan(&w.env(), &unit, "plan").unwrap();
        assert_eq!(answer["phase"], "plan", "the question is not answered");
        assert_eq!(w.row(&first)["blocks"], json!(["question"]));
        let (question, _) = w.messages.list("c1").unwrap().remove(0);
        let dismissed = StatePatch {
            dismissed_at: Some(1),
            ..Default::default()
        };
        w.messages.patch(&question.id, &dismissed).unwrap();
        w.advance();
        assert_eq!(w.phase(&first), "implement");
        assert_eq!(w.events("phase_open").len(), 1);
        let waiting = w.planned(&second);
        assert_eq!(w.phase(&second), "plan");
        assert_eq!(
            w.row(&second)["waiting"],
            json!({"cause": "phase", "phase": "implement", "position": 1})
        );
        w.units
            .set_state(&UnitId::new(unit), UnitState::Done)
            .unwrap();
        settle(&w.env()).unwrap();
        assert_eq!(
            (w.phase(&first), w.phase(&second)),
            ("failed".into(), "implement".into())
        );
        let told = w.events("phase_open");
        assert_eq!(told[1].0.as_deref(), Some(format!("s-{second}").as_str()));
        // A boot tells what is not told, and nothing twice.
        boot(&w.env()).unwrap();
        assert_eq!(w.events("phase_open").len(), 2, "unit {waiting}");
    });
}

impl World {
    /// Records a plan of `unit`, which works on `task`. The answer, which says what `list_queue` and
    /// `task_state` say of the task (#2903 SC-003).
    fn planned_as_shown(&self, unit: &str, task: &str) -> Value {
        let (answer, _) = record_plan(&self.env(), unit, "plan").unwrap();
        assert_eq!(answer["task"], *task);
        self.agree(&answer, &["phase", "waiting", "blocks", "on_hold"], task);
        let state = task_state(&self.env(), unit).unwrap().unwrap();
        assert_eq!(state["id"], *task);
        self.agree(&state, &["phase", "waiting"], task);
        answer
    }

    /// `fields` of `answer` are those of the row of `task`.
    fn agree(&self, answer: &Value, fields: &[&str], task: &str) {
        let row = self.row(task);
        for field in fields {
            let given = answer.get(*field);
            assert_eq!(given, Some(&row[*field]), "{field} of {answer}");
        }
    }
}

/// Every text in `has` is in the next step of `answer`, and none in `lacks`.
fn next_says(answer: &Value, has: &[&str], lacks: &[&str]) {
    let next = answer["next"].as_str().unwrap();
    for word in has {
        assert!(next.contains(word), "{word}: {next}");
    }
    for word in lacks {
        assert!(!next.contains(word), "{word}: {next}");
    }
}

#[test]
fn the_plan_answer_names_the_place_in_the_line_for_implement() {
    each(|w| {
        w.queue.set_kanban(limits(3, 1, 6, 10));
        let tasks = ["one", "two", "three"].map(|title| w.add("a", title, None));
        let units = tasks.each_ref().map(|task| w.start(task));
        let moved = w.planned_as_shown(&units[0], &tasks[0]);
        assert_eq!(
            (&moved["phase"], &moved["waiting"]),
            (&json!("implement"), &Value::Null)
        );
        next_says(&moved, &["go on: implement the plan"], &["position"]);
        for (at, place) in [(1, "position 1"), (2, "position 2")] {
            let waits = w.planned_as_shown(&units[at], &tasks[at]);
            assert_eq!(waits["phase"], "plan");
            assert_eq!(
                waits["waiting"],
                json!({"cause": "phase", "phase": "implement", "position": at})
            );
            let says = [
                "PLAN",
                "a place in IMPLEMENT",
                place,
                "nd your turn",
                "`phase_open`",
            ];
            next_says(&waits, &says, &["question"]);
        }
        // Its place gets better by itself: the state says so, as the board does.
        w.units
            .set_state(&UnitId::new(units[0].clone()), UnitState::Done)
            .unwrap();
        settle(&w.env()).unwrap();
        let state = task_state(&w.env(), &units[2]).unwrap().unwrap();
        assert_eq!(state["waiting"]["position"], 1);
        w.agree(&state, &["phase", "waiting"], &tasks[2]);
        assert_eq!(task_state(&w.env(), &units[0]).unwrap(), None, "it is over");
        assert_eq!(task_state(&w.env(), "no unit").unwrap(), None);
    });
}

#[test]
fn the_plan_answer_names_each_cause_that_blocks_and_no_place() {
    each(|w| {
        // IMPLEMENT is full: without its mark each of these would wait for a place there.
        w.queue.set_kanban(limits(6, 1, 6, 10));
        let full = w.add("a", "full", None);
        let first = w.add("a", "first", None);
        w.planned(&first);
        w.report(&first, 12);
        w.planned(&full);
        let asks = w.add("a", "asks", None);
        let [lost, both] = ["lost", "both"].map(|title| w.add("a", title, Some(&first)));
        let units = [&asks, &lost, &both].map(|task| w.start(task));
        for unit in [&units[0], &units[2]] {
            w.message(MessageKind::Question, unit, None, vec![]);
        }
        let ended = w.queue.get(&first).unwrap().unwrap().unit.unwrap();
        w.units
            .set_state(&UnitId::new(ended), UnitState::Done)
            .unwrap();
        w.advance();
        assert_eq!(
            w.phase(&first),
            "failed",
            "closed with an open pull request"
        );

        let (question, dependency) = ("your question", "the task it comes after");
        let none = ["position", "a place", "phase_open"];
        let cases = [
            (&asks, json!(["question"]), vec![question], dependency),
            (&lost, json!(["dependency"]), vec![dependency], question),
            (
                &both,
                json!(["question", "dependency"]),
                vec![question, dependency],
                "position",
            ),
        ];
        for (unit, (task, blocks, has, lacks)) in units.iter().zip(cases) {
            let answer = w.planned_as_shown(unit, task);
            assert_eq!(answer["phase"], "plan");
            assert_eq!(answer["waiting"], Value::Null, "{answer}");
            let sorted = |v: &Value| {
                let all = v.as_array().unwrap().iter();
                all.map(|c| c.as_str().unwrap().to_owned())
                    .collect::<std::collections::BTreeSet<_>>()
            };
            assert_eq!(sorted(&answer["blocks"]), sorted(&blocks));
            next_says(&answer, &has, &[&none[..], &[lacks]].concat());
        }
    });
}

#[test]
fn the_plan_answer_of_a_task_on_hold_or_after_one_says_what_it_waits_for() {
    each(|w| {
        w.queue.set_kanban(limits(1, 1, 6, 10));
        let full = w.add("a", "full", None);
        w.planned(&full);
        let task = w.add("a", "held", None);
        let unit = w.start(&task);
        w.order(|b| assert!(b.hold(&task, &jaro(), None, w.now)));
        let held = w.planned_as_shown(&unit, &task);
        assert_eq!(held["on_hold"]["by"], "jaro");
        next_says(
            &held,
            &["on hold", "nd your turn", "you are told"],
            &["position", "a place"],
        );
        // It is resumed while another has its place in PLAN.
        w.start(&w.add("a", "other", None));
        w.order(|b| assert!(b.resume(&task, w.now)));
        let resumed = w.planned_as_shown(&unit, &task);
        assert_eq!(resumed["on_hold"], Value::Null);
        assert_eq!(resumed["waiting"]["phase"], "implement", "{resumed}");
        next_says(
            &resumed,
            &["a place in IMPLEMENT", "position 1"],
            &["on hold"],
        );
    });
}

/// The process ends after a move is stored and before it is told: the next boot tells it, once.
#[test]
fn a_move_that_was_stored_and_not_told_is_told_at_the_next_boot() {
    each(|w| {
        w.queue.set_kanban(limits(3, 1, 6, 10));
        let (first, second) = (w.add("a", "one", None), w.add("a", "two", None));
        let unit = w.planned(&first);
        w.planned(&second);
        let told = w.events("phase_open").len();
        w.units
            .set_state(&UnitId::new(unit), UnitState::Done)
            .unwrap();
        let units = w.units.units().unwrap();
        let reads = Reads {
            units: &units,
            selections: &Default::default(),
            registry: None,
            removed: None,
            lost: None,
            back: None,
            daemons: None,
            fresh: false,
            now: w.now,
        };
        w.queue.advance(reads).unwrap();
        assert_eq!(w.phase(&second), "implement");
        assert_eq!(w.events("phase_open").len(), told, "nothing told yet");
        for _ in 0..2 {
            boot(&w.env()).unwrap();
            assert_eq!(w.events("phase_open").len(), told + 1);
        }
    });
}

#[test]
fn a_dependent_waits_without_a_place_until_its_dependency_is_in_review() {
    each(|w| {
        w.queue.set_kanban(limits(3, 3, 6, 1));
        let first = w.add("a", "one", None);
        let second = w.add("a", "two", Some(&first));
        w.planned(&first);
        let selection = ["a".to_owned()];
        assert_eq!(
            claim(&w.env(), "c1", &selection, &second, false)
                .unwrap_err()
                .code,
            "task_waiting",
            "it starts when the first is in CI"
        );
        let one = w.report(&first, 12);
        w.planned(&second);
        let two = w.report(&second, 13);
        w.read(&two, PrState::Open, Ci::Passing);
        let row = w.row(&second);
        assert_eq!(
            (&row["phase"], &row["holds_slot"]),
            (&json!("ci"), &json!(false))
        );
        assert_eq!(row["waiting"]["cause"], "dependency");
        let listed = w.call("c1", "list_queue", json!({})).unwrap();
        assert_eq!(
            listed["boards"][0]["phases"]["ci"],
            json!({"n": 1, "limit": 6, "on_hold": 0, "paused": 1, "released": 0})
        );
        w.read(&one, PrState::Open, Ci::Passing);
        assert_eq!(
            w.phase(&first),
            "review_ship",
            "its dependent does not hold it up"
        );
        assert_eq!(w.phase(&second), "ci", "REVIEW/SHIP is full");
        w.read(&one, PrState::Merged, Ci::Passing);
        assert_eq!(
            (w.phase(&first), w.phase(&second)),
            ("handoff".into(), "review_ship".into())
        );
    });
}

#[test]
fn an_item_ends_by_its_workers_done_its_unit_and_its_coordinator() {
    each(|w| {
        let ids: Vec<String> = ["done", "linking", "closed", "removed", "waits"]
            .iter()
            .map(|t| w.add(if *t == "done" { "b" } else { "a" }, t, None))
            .collect();
        let done = w.start(&ids[0]);
        w.message(MessageKind::Done, &done, Some(Outcome::Succeeded), vec![]);
        w.advance();
        assert_eq!(w.phase(&ids[0]), "handoff", "no pull request to wait for");
        let linking = w.start(&ids[1]);
        let pr = PrRef {
            project: "a".to_owned(),
            repository: "repo".to_owned(),
            number: 5,
        };
        w.message(
            MessageKind::Done,
            &linking,
            Some(Outcome::Succeeded),
            vec![pr],
        );
        w.advance();
        assert_eq!(w.phase(&ids[1]), "plan", "its links are not stored yet");
        let closed = w.planned(&ids[2]);
        w.report(&ids[2], 9);
        w.message(MessageKind::Done, &closed, Some(Outcome::Succeeded), vec![]);
        w.units
            .set_state(&UnitId::new(closed), UnitState::Done)
            .unwrap();
        w.advance();
        assert_eq!(
            w.phase(&ids[2]),
            "failed",
            "closed with an open pull request"
        );
        w.start(&ids[3]);
        close_coordinator(&w.env(), "c1").unwrap();
        assert_eq!(w.phase(&ids[3]), "failed");
        assert_eq!(w.phase(&ids[4]), "cancelled");
    });
}

#[test]
fn missing_checks_are_told_once_after_ten_minutes() {
    each(|mut w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let monitor = w.report(&task, 12);
        w.read(&monitor, PrState::Open, Ci::None);
        assert_eq!(w.row(&task)["waiting"]["cause"], "no_checks");
        w.now += 599;
        w.advance();
        assert!(w.events("no_checks").is_empty());
        w.now += 1;
        w.advance();
        w.now += 900;
        w.advance();
        assert_eq!(w.events("no_checks").len(), 1);
    });
}

#[test]
fn capacity_free_names_the_phase_and_comes_once_per_free_place() {
    each(|w| {
        w.queue.set_kanban(limits(1, 2, 6, 10));
        let (first, second) = (w.add("a", "one", None), w.add("a", "two", None));
        let unit = w.start(&first);
        let running = ["c1".to_owned()];
        // Refused for capacity: only then is it told (#2883).
        claim(&w.env(), "c1", &["a".to_owned()], &second, false).unwrap_err();
        emit_capacity_free(&w.env(), &running, true).unwrap();
        assert!(w.events("capacity_free").is_empty(), "PLAN is full");
        record_plan(&w.env(), &unit, "plan").unwrap();
        emit_capacity_free(&w.env(), &running, true).unwrap();
        emit_capacity_free(&w.env(), &running, true).unwrap();
        assert_eq!(w.events("capacity_free").len(), 1);
        let all = w.messages.list("c1").unwrap();
        let free = all
            .iter()
            .find(|(m, _)| m.message.event_type.as_deref() == Some("capacity_free"))
            .unwrap();
        let body: Value = serde_json::from_str(&free.0.message.body).unwrap();
        assert_eq!(body["tasks"][0]["target"], "plan", "{body}");
    });
}

/// #3060 FR-013: a task that waits for its coordinator is not named, until that one tries to start it.
#[test]
fn capacity_free_leaves_out_a_task_that_is_not_ready() {
    each(|w| {
        let (task, other) = (w.add("a", "one", None), w.add("a", "two", None));
        w.start(&task);
        let session = format!("s-{task}");
        let units = w.units.units().unwrap();
        let worker = units
            .iter()
            .find(|u| u.session_id.as_deref() == Some(&*session));
        let missing = vec!["a goal".to_owned()];
        report_not_ready::run(&w.env(), worker.unwrap(), missing).unwrap();
        let named = || {
            w.queue.mark_capacity_refused("c1", w.now).unwrap();
            emit_capacity_free(&w.env(), &["c1".to_owned()], true).unwrap();
            let told = w.bodies("capacity_free", None);
            for (m, _) in w.messages.list("c1").unwrap() {
                let acked = StatePatch {
                    acked_at: Some(w.now),
                    ..Default::default()
                };
                w.messages.patch(&m.id, &acked).unwrap();
            }
            let last = told.last().map(|body| body["tasks"].clone());
            let ids = last.map(|tasks| tasks.as_array().unwrap().clone());
            let ids = ids.unwrap_or_default().into_iter();
            (told.len(), ids.map(|t| t["id"].clone()).collect::<Vec<_>>())
        };
        assert_eq!(named(), (1, vec![json!(other)]));
        let unit = w.start(&other);
        assert_eq!(named().0, 1, "nothing else can start");
        w.queue.set_kanban(limits(1, 2, 6, 10));
        let judged = |_: &str| Ok(FixedFlow::of_a_test());
        let sel = ["a".to_owned()];
        let refused = admit(&w.env(), "c1", &sel, &task, false, &mut { judged }).unwrap_err();
        assert_eq!(refused.code, "no_capacity");
        w.units
            .set_state(&UnitId::new(unit), UnitState::Done)
            .unwrap();
        settle(&w.env()).unwrap();
        assert_eq!(named(), (2, vec![json!(task)]));
    });
}

/// The kind case `queue::the_coordinator_starts_queued_tasks_and_hears_when_capacity_frees` in
/// process: a closed unit's place is told only after a start was refused for it (#2883).
#[test]
fn a_closed_unit_is_told_only_to_a_coordinator_refused_for_its_place() {
    each(|w| {
        w.queue.set_kanban(limits(2, 2, 6, 10));
        let (first, second) = (w.add("a", "one", None), w.add("a", "two", None));
        let zeta = w.add("a", "zeta", None);
        let running = ["c1".to_owned()];
        let close = |unit: String| {
            w.units
                .set_state(&UnitId::new(unit), UnitState::Done)
                .unwrap();
            settle(&w.env()).unwrap();
            emit_capacity_free(&w.env(), &running, true).unwrap();
        };
        let (one, two) = (w.start(&first), w.start(&second));
        close(one);
        assert!(w.events("capacity_free").is_empty(), "never refused");
        w.queue.set_kanban(limits(1, 2, 6, 10));
        let refused = claim(&w.env(), "c1", &["a".to_owned()], &zeta, false).unwrap_err();
        assert_eq!(refused.code, "no_capacity");
        close(two);
        assert_eq!(w.events("capacity_free").len(), 1);
    });
}

#[test]
fn a_plan_is_checked_and_an_issue_needs_a_known_repository() {
    each(|w| {
        let task = w.add("a", "one", None);
        assert_eq!(
            w.row(&task)["issue"],
            json!({"repository": "repo", "number": 7})
        );
        let unit = w.start(&task);
        let refused = |plan: &str| record_plan(&w.env(), &unit, plan).unwrap_err().code;
        assert_eq!(refused("  "), "empty_plan");
        assert_eq!(refused(&"x".repeat(16 * 1024 + 1)), "too_large");
        for (issue, code) in [
            (
                json!({"number": 1, "repository": "nope"}),
                "unknown_repository",
            ),
            (json!({"number": 0}), "invalid_argument"),
        ] {
            let args = json!({"project": "a", "title": "t", "brief": "b", "issue": issue});
            assert_eq!(w.call("c1", "enqueue_task", args).unwrap_err(), code);
        }
    });
}

/// What the fake answers a request: a status and a body, or nothing.
type Answer = Result<(u16, Value), NoAnswer>;

/// GitHub's issue comments: a scripted answer first, then the real behaviour.
#[derive(Default)]
struct FakeIssue {
    comments: Mutex<BTreeMap<u64, String>>,
    script: Mutex<VecDeque<(&'static str, Answer)>>,
    sent: Mutex<Vec<String>>,
}

/// The issue, shared with its test.
struct Shared(Arc<FakeIssue>);

impl GhRest for Shared {
    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Answer {
        self.0.send(method, path, body)
    }
}

impl GhRest for FakeIssue {
    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Answer {
        self.sent.lock().unwrap().push(format!("{method} {path}"));
        let mut comments = self.comments.lock().unwrap();
        let text = || body.unwrap()["body"].as_str().unwrap().to_owned();
        let mut script = self.script.lock().unwrap();
        let scripted = script
            .front()
            .is_some_and(|(m, _)| *m == method)
            .then(|| script.pop_front().unwrap().1);
        if let Some(Err(NoAnswer)) = scripted {
            // The request arrived; its answer is lost.
            comments.insert(100, text());
        }
        if let Some(answer) = scripted {
            return answer;
        }
        Ok(match method {
            "POST" => {
                let id = comments.len() as u64 + 1;
                comments.insert(id, text());
                (201, json!({"id": id}))
            }
            "PATCH" => {
                let id = path.rsplit('/').next().unwrap().parse().unwrap();
                match comments.get_mut(&id) {
                    Some(c) => {
                        *c = text();
                        (200, json!({"id": id}))
                    }
                    None => (404, json!({})),
                }
            }
            _ => {
                let all = comments.iter().map(|(id, b)| json!({"id": id, "body": b}));
                (200, all.collect())
            }
        })
    }
}

#[test]
fn a_plan_is_one_comment_edited_later_and_found_again_after_a_lost_answer() {
    each(|w| {
        w.queue.set_kanban(limits(3, 1, 6, 10));
        // IMPLEMENT is taken, so the plan can be recorded again.
        w.planned(&w.add("b", "other", None));
        claim(
            &w.env(),
            "c1",
            &["a".to_owned()],
            &w.add("a", "f", None),
            true,
        )
        .unwrap();
        let task = w.add("a", "one", None);
        let unit = w.start(&task);
        record_plan(&w.env(), &unit, "version one").unwrap();
        let issue = Arc::new(FakeIssue::default());
        let to = |due: &DuePlan| {
            if due.project == "b" {
                return Err(CiReason::NoToken);
            }
            Ok(Target {
                repo: GithubRepo::from_remote_url("https://github.com/octo/repo").unwrap(),
                gh: Box::new(Shared(issue.clone())),
            })
        };
        issue
            .script
            .lock()
            .unwrap()
            .push_back(("POST", Err(NoAnswer)));
        assert!(post_due(&w.queue, &w.posting, &|| w.now, &to).unwrap());
        let plan = || w.queue.board(&[]).unwrap().plans[&task].clone();
        assert_eq!(plan().post_error.as_deref(), Some("unavailable"));
        assert_eq!(w.phase(&task), "plan", "only IMPLEMENT holds it");
        assert!(
            !post_due(&w.queue, &w.posting, &|| w.now + 59, &to).unwrap(),
            "not yet"
        );
        post_due(&w.queue, &w.posting, &|| w.now + 60, &to).unwrap();
        assert!(plan().posted && plan().post_error.is_none());
        assert_eq!(
            issue.comments.lock().unwrap().len(),
            1,
            "found by its marker"
        );
        record_plan(&w.env(), &unit, "version two").unwrap();
        assert!(!plan().posted);
        // Two runs at once: one holds the plan.
        let due = w.queue.due_plans(w.now + 61).unwrap();
        let mine = due.iter().find(|d| d.task == task).unwrap();
        assert!(w.queue.claim_plan(mine, w.now + 61).unwrap());
        assert!(!w.queue.claim_plan(mine, w.now + 61).unwrap());
        post_due(&w.queue, &w.posting, &|| w.now + 121, &to).unwrap();
        let comments = issue.comments.lock().unwrap().clone();
        assert_eq!(comments.len(), 1);
        let body = comments.values().next().unwrap();
        assert!(
            body.contains("version two") && body.contains(&marker(&task)),
            "{body}"
        );
        let other = w.queue.board(&[]).unwrap();
        let failed = other
            .plans
            .values()
            .filter(|p| p.post_error.as_deref() == Some("no_token"));
        assert_eq!(failed.count(), 1);
    });
}

#[test]
fn the_labels_of_an_issue_are_read_and_a_refusal_names_its_class() {
    let repo = GithubRepo::from_remote_url("https://github.com/octo/repo").unwrap();
    let issue = Arc::new(FakeIssue::default());
    let mut answers = issue.script.lock().unwrap();
    answers.push_back((
        "GET",
        Ok((200, json!({"labels": [{"name": "fast-path"}, "bug"]}))),
    ));
    answers.push_back(("GET", Ok((401, json!({})))));
    answers.push_back((
        "GET",
        Ok((403, json!({"message": "API rate limit exceeded"}))),
    ));
    drop(answers);
    let github = Repository {
        repo: &repo,
        gh: &*issue,
    };
    assert_eq!(github.labels(7).unwrap(), ["fast-path", "bug"]);
    assert_eq!(github.labels(7).unwrap_err().reason, FlowUnread::Refused);
    let limited = github.labels(7).unwrap_err();
    assert_eq!(limited.reason, FlowUnread::Refused);
    assert_eq!(
        limited.detail,
        "the labels of issue #7 of github.com/octo/repo: GitHub answered 403: API rate limit exceeded"
    );
    assert_eq!(
        issue.sent.lock().unwrap()[0],
        "GET repos/octo/repo/issues/7"
    );
}

/// A message store whose inserts fail while `down`.
struct Flaky<'a> {
    inner: &'a SqlMessageStore,
    down: AtomicBool,
}

impl MessageStore for Flaky<'_> {
    fn insert(&self, message: NewMessage, now: i64) -> Result<Insert, StoreError> {
        if self.down.load(Ordering::SeqCst) {
            return Err(StoreError::Corrupt {
                path: "messages".into(),
                reason: "down".to_owned(),
            });
        }
        self.inner.insert(message, now)
    }
    fn list(&self, coordinator: &str) -> Result<Vec<(StoredMessage, MessageState)>, StoreError> {
        self.inner.list(coordinator)
    }
    fn list_all(&self) -> Result<Vec<(StoredMessage, MessageState)>, StoreError> {
        self.inner.list_all()
    }
    fn patch(&self, id: &str, patch: &StatePatch) -> Result<bool, StoreError> {
        self.inner.patch(id, patch)
    }
    fn mark(&self, ids: &[String], patch: &StatePatch) -> Result<(), StoreError> {
        self.inner.mark(ids, patch)
    }
    fn claim_answer(&self, id: &str, by: &AnsweredBy, answer: &str) -> Result<bool, StoreError> {
        self.inner.claim_answer(id, by, answer)
    }
    fn release_answer(&self, id: &str, answer: &str) -> Result<bool, StoreError> {
        self.inner.release_answer(id, answer)
    }
}

/// IMPLEMENT (1) is held by a worker that just failed, and a planned item waits for it: the next
/// board run moves that item and has to tell its worker. The waiting item, and one of "b" in TODO.
fn one_waits_for_a_place_that_is_free(w: &World) -> (String, String) {
    w.queue.set_kanban(limits(3, 1, 6, 10));
    let (first, second) = (w.add("a", "one", None), w.add("a", "two", None));
    let unit = w.planned(&first);
    w.planned(&second);
    let third = w.add("b", "three", None);
    w.units
        .set_state(&UnitId::new(unit), UnitState::Done)
        .unwrap();
    (second, third)
}

/// The sessions whose pointer is parked, each once.
fn parked(w: &World) -> Vec<Option<String>> {
    let taken = w.outbox.take_parked(&w.messages, w.now);
    taken.into_iter().map(|(_, p)| p.session).collect()
}

#[test]
fn an_event_that_cannot_be_stored_fails_no_start_and_is_told_by_a_later_tick() {
    each(|w| {
        let (second, third) = one_waits_for_a_place_that_is_free(&w);
        let flaky = Flaky {
            inner: &w.messages,
            down: true.into(),
        };
        let env = QueueEnv {
            messages: &flaky,
            ..w.env()
        };
        claim(&env, "c1", &["b".to_owned()], &third, false).expect("the start is stored");
        assert_eq!(w.phase(&second), "implement");
        assert!(tell_missed(&env).is_empty(), "still down");
        assert!(w
            .events("phase_open")
            .iter()
            .all(|e| { e.0.as_deref() != Some(format!("s-{second}").as_str()) }));
        flaky.down.store(false, Ordering::SeqCst);
        let told = tell_missed(&env);
        let session = Some(format!("s-{second}"));
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0].session, session);
        assert!(tell_missed(&env).is_empty(), "told once");
    });
}

#[test]
fn a_move_inside_another_call_leaves_its_pointer_to_type() {
    type Op = fn(&World, &str);
    let ops: [(&str, Op); 6] = [
        ("a start", |w, third| {
            claim(&w.env(), "c1", &["b".to_owned()], third, false).unwrap();
        }),
        ("a refused start", |w, third| {
            claim(&w.env(), "c1", &[], third, false).unwrap_err();
        }),
        ("a refused cancel", |w, _| {
            cancel_task::run(&w.env(), Asker::Coordinator("c1"), "no-such-task").unwrap_err();
        }),
        ("a removed coordinator", |w, _| {
            close_coordinator(&w.env(), "c2").unwrap();
        }),
        ("a failed start", |w, third| {
            // Claimed while nothing could move, so only the undo moves the waiting item.
            let units = Arc::new(MemoryUnitStore::default());
            let still = QueueEnv {
                units: &*units,
                ..w.env()
            };
            claim(&still, "c1", &["b".to_owned()], third, false).unwrap();
            assert!(parked(w).is_empty());
            let refused = CoordinatorCallError::new("no_capacity", "no daemon has room");
            link_start(&w.env(), third, Err(refused)).unwrap_err();
        }),
        ("a boot", |w, _| {
            let units = w.units.units().unwrap();
            let reads = Reads {
                units: &units,
                selections: &Default::default(),
                registry: None,
                removed: None,
                lost: None,
                back: None,
                daemons: None,
                fresh: false,
                now: w.now,
            };
            w.queue.advance(reads).unwrap();
            boot(&w.env()).unwrap();
        }),
    ];
    for (what, op) in ops {
        each(|w| {
            let (second, third) = one_waits_for_a_place_that_is_free(&w);
            op(&w, &third);
            assert_eq!(w.phase(&second), "implement", "{what}");
            assert_eq!(parked(&w), [Some(format!("s-{second}"))], "{what}");
        });
    }
}

#[test]
fn a_parked_pointer_waits_ten_minutes_and_is_then_no_longer_outstanding() {
    each(|w| {
        let _ = one_waits_for_a_place_that_is_free(&w);
        let pointers = settle(&w.env()).unwrap();
        w.outbox.park(w.now, pointers.clone());
        w.outbox.park(w.now + 5, pointers.clone());
        let taken = w.outbox.take_parked(&w.messages, w.now + 599);
        assert_eq!(taken.len(), 1, "one per reader");
        w.outbox.park(w.now, pointers.clone());
        assert!(w.outbox.take_parked(&w.messages, w.now + 600).is_empty());
        w.outbox.park(w.now, pointers);
        assert!(
            parked(&w).is_empty(),
            "after ten minutes nothing is outstanding: the next message types a new one"
        );
    });
}

/// M1 re-review F3: a restart loses the parked pointers, and a message with one outstanding stops
/// every later pointer to its reader.
#[test]
fn a_restart_types_the_pointers_that_are_outstanding_once_for_each_reader() {
    each(|w| {
        let (second, _) = one_waits_for_a_place_that_is_free(&w);
        settle(&w.env()).unwrap();
        // A new process: nothing is parked.
        let outbox = Outbox::default();
        let env = QueueEnv {
            outbox: &outbox,
            ..w.env()
        };
        boot(&env).unwrap();
        let sessions = || -> Vec<Option<String>> {
            let taken = outbox.take_parked(&w.messages, w.now);
            taken.into_iter().map(|(_, p)| p.session).collect()
        };
        assert_eq!(sessions(), [Some(format!("s-{second}"))]);
        boot(&env).unwrap();
        for (m, _) in w.messages.list("c1").unwrap() {
            let read = StatePatch {
                acked_at: Some(1),
                ..Default::default()
            };
            w.messages.patch(&m.id, &read).unwrap();
        }
        assert!(sessions().is_empty(), "it was read");
        boot(&env).unwrap();
        assert!(sessions().is_empty(), "nothing is unread");
    });
}

#[test]
fn a_parked_pointer_is_dropped_once_its_message_is_read() {
    each(|w| {
        let (second, _) = one_waits_for_a_place_that_is_free(&w);
        w.outbox.park(w.now, settle(&w.env()).unwrap());
        let session = Some(format!("s-{second}"));
        for (m, _) in w.messages.list("c1").unwrap() {
            if m.message.to_session == session {
                let read = StatePatch {
                    acked_at: Some(1),
                    ..Default::default()
                };
                w.messages.patch(&m.id, &read).unwrap();
            }
        }
        assert!(parked(&w).is_empty(), "it was read");
    });
}

/// The world with a planned item in "a" and one in "b", both with a plan to post.
fn two_plans(w: &World) {
    w.planned(&w.add("a", "one", None));
    w.planned(&w.add("b", "two", None));
}

fn octo(gh: Box<dyn GhRest>) -> Target {
    Target {
        repo: GithubRepo::from_remote_url("https://github.com/octo/repo").unwrap(),
        gh,
    }
}

/// GitHub that takes `takes` seconds of the shared clock for every request.
struct Slow<'a> {
    issue: &'a FakeIssue,
    clock: &'a AtomicI64,
    takes: i64,
}

impl GhRest for Slow<'_> {
    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Answer {
        self.clock.fetch_add(self.takes, Ordering::SeqCst);
        self.issue.send(method, path, body)
    }
}

#[test]
fn every_plan_is_claimed_at_its_own_time() {
    each(|w| {
        two_plans(&w);
        let clock: &'static AtomicI64 = Box::leak(Box::new(AtomicI64::new(w.now)));
        let now = || clock.load(Ordering::SeqCst);
        let rivals = Mutex::new(Vec::new());
        let to = |due: &DuePlan| {
            rivals
                .lock()
                .unwrap()
                .push(w.queue.claim_plan(due, now()).unwrap());
            clock.fetch_add(61, Ordering::SeqCst);
            Err(CiReason::NoToken)
        };
        post_due(&w.queue, &w.posting, &now, &to).unwrap();
        assert_eq!(*rivals.lock().unwrap(), [false, false], "each is held");
    });
}

#[test]
fn no_request_is_sent_once_its_claim_is_older_than_twenty_seconds() {
    for (takes, sent) in [(20, 2), (21, 1)] {
        each(|w| {
            w.planned(&w.add("a", "one", None));
            let clock: &'static AtomicI64 = Box::leak(Box::new(AtomicI64::new(w.now)));
            let issue: &'static FakeIssue = Box::leak(Box::default());
            let to = |_: &DuePlan| {
                Ok(octo(Box::new(Slow {
                    issue,
                    clock,
                    takes,
                })))
            };
            let now = || clock.load(Ordering::SeqCst);
            post_due(&w.queue, &w.posting, &now, &to).unwrap();
            assert_eq!(issue.sent.lock().unwrap().len(), sent, "{takes} s each");
        });
    }
}

#[test]
fn a_run_whose_claim_was_taken_over_stores_nothing() {
    each(|w| {
        w.planned(&w.add("a", "one", None));
        let due = w.queue.due_plans(w.now).unwrap().remove(0);
        assert!(w.queue.claim_plan(&due, w.now).unwrap());
        assert!(w.queue.claim_plan(&due, w.now + 60).unwrap(), "taken over");
        w.queue.plan_posted(&due, "1", w.now).unwrap();
        assert!(!w.queue.board(&[]).unwrap().plans[&due.task].posted);
        w.queue
            .plan_failed(&due, "unavailable", w.now + 1, w.now)
            .unwrap();
        let plan = w.queue.board(&[]).unwrap().plans[&due.task].clone();
        assert_eq!(plan.post_error, None);
        assert!(!w.queue.claim_plan(&due, w.now + 61).unwrap(), "still held");
        w.queue.plan_posted(&due, "1", w.now + 60).unwrap();
        assert!(w.queue.board(&[]).unwrap().plans[&due.task].posted);
    });
}

#[test]
fn a_second_run_in_the_process_posts_nothing_while_one_runs() {
    each(|w| {
        two_plans(&w);
        let asked = Mutex::new(0);
        let to = |_: &DuePlan| {
            *asked.lock().unwrap() += 1;
            Err(CiReason::NoToken)
        };
        let run = w.posting.lock().unwrap();
        assert!(!post_due(&w.queue, &w.posting, &|| w.now, &to).unwrap());
        assert_eq!(*asked.lock().unwrap(), 0);
        drop(run);
        assert!(post_due(&w.queue, &w.posting, &|| w.now, &to).unwrap());
        assert_eq!(*asked.lock().unwrap(), 2);
    });
}

#[test]
fn a_failed_start_tells_the_others_that_its_place_is_free_and_not_its_own_coordinator() {
    each(|w| {
        w.queue.set_kanban(limits(1, 2, 6, 10));
        let mine = w.add("a", "mine", None);
        let args = json!({"project": "a", "title": "theirs", "brief": "go"});
        let theirs = w.call("c2", "enqueue_task", args).unwrap();
        let theirs = theirs["id"].as_str().unwrap();
        let (selection, running) = (["a".to_owned()], ["c1".to_owned(), "c2".to_owned()]);
        claim(&w.env(), "c1", &selection, &mine, false).unwrap();
        claim(&w.env(), "c2", &selection, theirs, false).unwrap_err();
        let before = w.queue.capacity().unwrap();
        let refused = CoordinatorCallError::new("no_capacity", "no daemon has room");
        link_start(&w.env(), &mine, Err(refused)).unwrap_err();
        let after = w.queue.capacity().unwrap();
        assert_eq!(
            after.of("c1"),
            before.of("c1"),
            "its own failure is no news"
        );
        assert_eq!(after.of("c2"), before.of("c2") + 1, "a place is free");
        let told: Vec<String> = running
            .into_iter()
            .filter(|c| after.of(c) != before.of(c))
            .collect();
        emit_capacity_free(&w.env(), &told, true).unwrap();
        let free = |c: &str| {
            let all = w.messages.list(c).unwrap();
            all.iter()
                .filter(|(m, _)| m.message.event_type.as_deref() == Some("capacity_free"))
                .count()
        };
        assert_eq!((free("c1"), free("c2")), (0, 1));
    });
}

#[test]
fn a_refused_fast_path_start_hears_of_a_place_in_implement() {
    each(|w| {
        w.queue.set_kanban(limits(1, 1, 6, 10));
        let holds = w.add("a", "holds implement", None);
        let unit = w.planned(&holds);
        w.start(&w.add("a", "holds plan", None));
        let fast = w.add("a", "fast", None);
        let refused = claim(&w.env(), "c1", &["a".to_owned()], &fast, true).unwrap_err();
        assert_eq!(refused.code, "no_capacity");
        let running = ["c1".to_owned()];
        emit_capacity_free(&w.env(), &running, true).unwrap();
        assert!(w.events("capacity_free").is_empty(), "both are full");
        w.units
            .set_state(&UnitId::new(unit), UnitState::Done)
            .unwrap();
        settle(&w.env()).unwrap();
        emit_capacity_free(&w.env(), &running, true).unwrap();
        let all = w.messages.list("c1").unwrap();
        let free = all
            .iter()
            .find(|(m, _)| m.message.event_type.as_deref() == Some("capacity_free"))
            .expect("IMPLEMENT is free");
        let body: Value = serde_json::from_str(&free.0.message.body).unwrap();
        assert_eq!(body["tasks"][0]["target"], "implement", "{body}");
        // Another coordinator's start marks nothing.
        let other = w.add("a", "other", None);
        claim(&w.env(), "c2", &["a".to_owned()], &other, true).unwrap_err();
        assert_eq!(w.row(&other)["fast_path"], false);
    });
}

#[test]
fn a_watched_pull_request_is_of_the_units_project_and_repositories() {
    let w = on(&dialect_handles().remove(0).1, Arc::default());
    let unit = NewUnit::new("a", "task-1", "d1").unwrap();
    let mut unit = w.units.start_unit(unit).unwrap();
    unit.workspace = Some(micold_core::coordination::unit::UnitWorkspace {
        repositories: vec!["repo".to_owned()],
        harness: None,
        sources: vec![],
    });
    let project_of = |named: &str| {
        ["a", "b"].contains(&named).then(|| ProjectRepos {
            identity: named.to_owned(),
            name: named.to_owned(),
            labels: vec!["repo".to_owned(), "other".to_owned()],
        })
    };
    let check = |project: &str, repository: &str| {
        watch_pr::belongs(&unit, &project_of, project, repository).map_err(|e| e.code)
    };
    assert_eq!(check("a", "repo"), Ok(()));
    assert_eq!(check("b", "repo"), Err("not_in_unit".to_owned()));
    assert_eq!(check("a", "other"), Err("not_in_unit".to_owned()));
    assert_eq!(check("a", "nope"), Err("unknown_repository".to_owned()));
}

#[test]
fn a_done_whose_pull_request_was_not_linked_ends_the_item() {
    each(|w| {
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        let pr = PrRef {
            project: "a".to_owned(),
            repository: "repo".to_owned(),
            number: 5,
        };
        w.message(MessageKind::Done, &unit, Some(Outcome::Succeeded), vec![pr]);
        w.advance();
        assert_eq!(w.phase(&task), "implement", "its links are not stored yet");
        // Linking ran, and another coordinator watches that pull request.
        reported(&w.env(), &unit, wall_ms()).unwrap();
        w.advance();
        assert_eq!(w.phase(&task), "handoff");
    });
}

#[test]
fn failed_checks_return_an_item_once_and_the_third_time_block_it() {
    each(|w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let stored = || w.queue.get(&task).unwrap().unwrap();
        for (round, head) in [(1, "h1"), (2, "h2"), (3, "h3")] {
            let monitor = w.report(&task, 12);
            // The first report goes to CI unread; a later one only on a read that shows new work.
            w.read_at(&monitor, head, "", PrState::Open, Ci::Pending);
            assert_eq!(w.phase(&task), "ci", "{head}");
            w.read_at(&monitor, head, "t1", PrState::Open, Ci::Failing);
            let t = stored();
            assert_eq!((w.phase(&task).as_str(), t.bounces), ("implement", round));
            assert_eq!(t.reported_at, None, "the work is reported again");
            assert_eq!(t.failure_log.len(), usize::try_from(round).unwrap());
            let last = t.failure_log.last().unwrap();
            assert_eq!((last.pr.as_str(), last.head.as_str()), ("repo#12", head));
            assert_eq!(last.checks[0].url.as_deref(), Some("https://ci/1"));
            w.read_at(&monitor, head, "t1", PrState::Open, Ci::Failing);
            assert_eq!(stored().bounces, round, "the same failure is no second one");
        }
        assert_eq!(stored().blocks(), [BlockCause::BounceLimit].into());
        w.advance();
        assert_eq!(stored().blocks(), [BlockCause::BounceLimit].into());
    });
}

#[test]
fn the_same_failure_reported_again_does_not_reach_ci_and_a_new_run_does() {
    each(|w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let monitor = w.report(&task, 12);
        w.read_at(&monitor, "h1", "t1", PrState::Open, Ci::Failing);
        assert_eq!(w.phase(&task), "implement");
        w.report(&task, 12);
        w.read_at(&monitor, "h1", "t1", PrState::Open, Ci::Failing);
        assert_eq!(w.phase(&task), "implement");
        w.read_at(&monitor, "h1", "t2", PrState::Open, Ci::Pending);
        assert_eq!(w.phase(&task), "ci");
        w.read_at(&monitor, "h1", "t2", PrState::Open, Ci::Passing);
        let t = w.queue.get(&task).unwrap().unwrap();
        assert_eq!((w.phase(&task).as_str(), t.bounces), ("review_ship", 0));
        assert!(t.failure_log.is_empty(), "green starts the count anew");
        w.read_at(&monitor, "h2", "t3", PrState::Open, Ci::Pending);
        assert_eq!(w.phase(&task), "ci", "a new commit is checked first");
    });
}

// Reports on a fresh read, and what is told (#2814 M2, T031, T032).

impl World {
    /// Plans `task` and brings it back with the failed checks of `head`; its unit and monitor.
    pub(super) fn bounced(&self, task: &str, head: &str) -> (String, String) {
        let unit = self.planned(task);
        let monitor = self.report(task, 12);
        self.read_at(&monitor, head, "t1", PrState::Open, Ci::Failing);
        assert_eq!(self.phase(task), "implement");
        (unit, monitor)
    }

    /// The bodies of the events of `kind` to `reader`.
    pub(super) fn bodies(&self, kind: &str, reader: Option<&str>) -> Vec<Value> {
        let all = self.messages.list("c1").unwrap();
        all.into_iter()
            .filter(|(m, _)| m.message.event_type.as_deref() == Some(kind))
            .filter(|(m, _)| m.message.to_session.as_deref() == reader)
            .map(|(m, _)| serde_json::from_str(&m.message.body).unwrap())
            .collect()
    }

    pub(super) fn blocks(&self, task: &str) -> Vec<&'static str> {
        let blocks = self.queue.get(task).unwrap().unwrap().blocks();
        blocks.into_iter().map(BlockCause::as_str).collect()
    }

    pub(super) fn store_read(&self, monitor: &str, details: PrDetails, head: &str, ci: Ci) {
        let m = self.prs.get(monitor).unwrap().unwrap();
        let read = PrRead::Read {
            state: PrState::Open,
            ci,
            failing_checks: vec![],
            review: Review::None,
            head: Some(head.to_owned()),
            branch: None,
            url: None,
            details: Box::new(details),
        };
        let env = PrEnv {
            prs: &self.prs,
            messages: &self.messages,
            units: &*self.units,
            now: self.now,
            facts: &micold_orchestrator::coordination::operations::judge_report::NoFacts,
        };
        apply_read(&env, &m, &read).unwrap();
    }
}

#[test]
fn a_report_after_a_return_is_judged_on_the_read_made_for_it() {
    each(|w| {
        let task = w.add("a", "one", None);
        let unit = w.start(&task);
        assert!(!returned_before(&w.env(), &unit).unwrap());
        record_plan(&w.env(), &unit, "p").unwrap();
        let monitor = w.report(&task, 12);
        w.read_at(&monitor, "h1", "t1", PrState::Open, Ci::Failing);
        assert!(returned_before(&w.env(), &unit).unwrap());
        // The read of the report shows the same failure: refused by the names of the checks.
        let at = wall_ms();
        let failed = PrDetails {
            checks: vec![CheckLink {
                name: "build".to_owned(),
                url: None,
            }],
            checks_key: "t1".to_owned(),
            ..PrDetails::default()
        };
        w.store_read(&monitor, failed, "h1", Ci::Failing);
        let refused = reported(&w.env(), &unit, at).unwrap_err();
        assert_eq!(refused.code, "checks_still_failed");
        assert!(refused.message.contains("build"), "{}", refused.message);
        assert!(refused.message.contains("push"), "{}", refused.message);
        assert_eq!(w.phase(&task), "implement");
        let stored = w.queue.get(&task).unwrap().unwrap();
        assert_eq!(stored.reported_at, None, "a refused report leaves nothing");
        // A push that the poller did not see yet.
        let at = wall_ms();
        w.store_read(&monitor, PrDetails::default(), "h2", Ci::Pending);
        reported(&w.env(), &unit, at).unwrap();
        assert_eq!(w.phase(&task), "ci");
    });
}

#[test]
fn a_report_while_github_cannot_be_read_waits_and_is_judged_later() {
    each(|w| {
        let task = w.add("a", "one", None);
        let (unit, monitor) = w.bounced(&task, "h1");
        reported(&w.env(), &unit, wall_ms() + 5_000).unwrap();
        assert_eq!(w.phase(&task), "implement");
        let m = w.prs.get(&monitor).unwrap().unwrap();
        let env = PrEnv {
            prs: &w.prs,
            messages: &w.messages,
            units: &*w.units,
            now: w.now,
            facts: &micold_orchestrator::coordination::operations::judge_report::NoFacts,
        };
        apply_read(&env, &m, &PrRead::Unreadable(CiReason::RateLimited)).unwrap();
        w.advance();
        assert_eq!(w.row(&task)["waiting"]["cause"], "github_unreadable");
        // The first read after the report shows the failure that returned it.
        w.prs_read_later(&task);
        w.read_at(&monitor, "h1", "t1", PrState::Open, Ci::Failing);
        assert_eq!(w.phase(&task), "implement");
        let session = format!("s-{task}");
        let told = w.bodies("returned", Some(&session));
        assert_eq!(told.len(), 2, "{told:?}");
        assert_eq!(told[1]["cause"], "checks_still_failed");
        w.advance();
        assert_eq!(w.bodies("returned", Some(&session)).len(), 2);
        assert_eq!(w.queue.get(&task).unwrap().unwrap().bounces, 1);
    });
}

impl World {
    /// Takes the report of `task` back to now, so that the next read is after it.
    pub(super) fn prs_read_later(&self, task: &str) {
        let unit = self.queue.get(task).unwrap().unwrap().unit.unwrap();
        reported(&self.env(), &unit, report_ms()).unwrap();
    }
}

#[test]
fn the_worker_reads_one_message_with_what_brought_its_item_back() {
    each(|w| {
        let task = w.add("a", "one", None);
        let (unit, monitor) = w.bounced(&task, "h1");
        let session = format!("s-{task}");
        let told = w.bodies("returned", Some(&session));
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["cause"], "checks_failed");
        assert_eq!(told[0]["bounces"], 1);
        assert_eq!(told[0]["max_ci_bounces"], 3);
        let pr = &told[0]["prs"][0];
        assert_eq!((&pr["pr"], &pr["head"]), (&json!("repo#12"), &json!("h1")));
        assert_eq!(
            pr["checks"],
            json!([{"name": "build", "url": "https://ci/1"}])
        );
        // It replaces the worker's own copies; the coordinator's stay.
        assert_eq!(
            w.bodies("ci_failed", Some(&session)),
            Vec::<Value>::new(),
            "{unit}"
        );
        assert_eq!(w.bodies("ci_failed", None).len(), 1);
        // A review comes with its link, a conflict with its commit.
        reported(&w.env(), &unit, report_ms()).unwrap();
        let review = PrDetails {
            changes_review: Some(ReviewLink {
                id: "r1".to_owned(),
                url: Some("https://gh/r1".to_owned()),
            }),
            ..PrDetails::default()
        };
        w.store_read(&monitor, PrDetails::default(), "h2", Ci::Pending);
        w.advance();
        assert_eq!(w.phase(&task), "ci");
        w.store_read(&monitor, review, "h2", Ci::Pending);
        w.advance();
        assert_eq!(w.phase(&task), "implement");
        let told = w.bodies("returned", Some(&session));
        assert_eq!(told[1]["cause"], "changes_requested");
        assert_eq!(told[1]["prs"][0]["review"], "https://gh/r1");
        reported(&w.env(), &unit, report_ms()).unwrap();
        w.store_read(&monitor, PrDetails::default(), "h3", Ci::Pending);
        w.advance();
        let facts = || w.queue.board(&[]).unwrap().pulls(&task).remove(0);
        assert!(facts().conflict_unknown && !facts().conflict);
        assert_eq!(facts().base, None, "nothing was read of it");
        let conflict = PrDetails {
            mergeable: Mergeable::Conflicting,
            base: Some("release/2".to_owned()),
            ..PrDetails::default()
        };
        w.store_read(&monitor, conflict, "h3", Ci::Pending);
        assert!(facts().conflict && !facts().conflict_unknown);
        assert_eq!(facts().base.as_deref(), Some("release/2"));
        w.advance();
        let told = w.bodies("returned", Some(&session));
        assert_eq!(told[2]["cause"], "conflict");
        assert_eq!(told[2]["prs"][0]["head"], "h3");
        // A crash left nothing untold, and nothing is told twice.
        boot(&w.env()).unwrap();
        assert_eq!(w.bodies("returned", Some(&session)).len(), 3);
    });
}

#[test]
fn a_plan_that_does_not_hold_goes_back_to_plan_with_its_reason() {
    each(|w| {
        let task = w.add("a", "one", None);
        let unit = w.start(&task);
        let of_unit = PlanOf::Unit(&unit);
        let refused = plan_invalid(&w.env(), of_unit, "no such API").unwrap_err();
        assert_eq!(refused.code, "wrong_phase");
        record_plan(&w.env(), &unit, "p").unwrap();
        let blank = plan_invalid(&w.env(), of_unit, " ").unwrap_err();
        assert_eq!(blank.code, "invalid_argument");
        let before = w.queue.capacity().unwrap().of("c2");
        let (answer, _) = plan_invalid(&w.env(), of_unit, "no such API").unwrap();
        let after = w.queue.capacity().unwrap().of("c2");
        assert_eq!(after, before + 1, "its place in IMPLEMENT is free");
        assert_eq!(answer["phase"], "plan");
        assert_eq!(w.phase(&task), "plan");
        let told = w.bodies("returned", Some(&format!("s-{task}")));
        assert_eq!(told[0]["cause"], "plan_invalid");
        assert_eq!(told[0]["reason"], "no such API");
        assert!(w.queue.plan(&task).unwrap().is_none(), "a new plan is due");
        // The coordinator says it of an item of its own queue.
        record_plan(&w.env(), &unit, "p2").unwrap();
        assert_eq!(w.phase(&task), "implement", "the reason is used up");
        let of = |coordinator| PlanOf::Task {
            coordinator,
            task: &task,
        };
        let refused = plan_invalid(&w.env(), of("c2"), "x").unwrap_err();
        assert_eq!(refused.code, "unknown_task");
        plan_invalid(&w.env(), of("c1"), "x").unwrap();
        assert_eq!(w.phase(&task), "plan");
    });
}

#[test]
fn the_dependency_of_a_started_item_is_changed_by_its_coordinator_and_removed_by_the_user() {
    each(|w| {
        let (a, b) = (w.add("a", "one", None), w.add("a", "two", None));
        w.planned(&a);
        let unit = w.planned(&b);
        let set = |after: Value| w.call("c1", "set_task_after", json!({"task": b, "after": after}));
        assert_eq!(set(json!(a)).unwrap()["after"], json!(a));
        assert_eq!(
            remove_dependency::run(&w.env(), &b).unwrap_err().code,
            "not_blocked"
        );
        assert_eq!(
            remove_dependency::run(&w.env(), "none").unwrap_err().code,
            "not_found"
        );
        let first = w.queue.get(&a).unwrap().unwrap().unit.unwrap();
        w.units
            .set_state(&UnitId::new(first), UnitState::Done)
            .unwrap();
        w.advance();
        assert_eq!(w.phase(&a), "failed");
        assert_eq!(w.blocks(&b), ["dependency"]);
        remove_dependency::run(&w.env(), &b).unwrap();
        assert_eq!(w.blocks(&b), Vec::<&str>::new());
        assert_eq!(w.queue.get(&b).unwrap().unwrap().task.after, None);
        w.units
            .set_state(&UnitId::new(unit), UnitState::Done)
            .unwrap();
        w.advance();
        assert_eq!(set(Value::Null), Err("task_finished".to_owned()));
    });
}

/// Makes the database refuse `event` on `table` where `when` holds, until [`allow`].
fn refuse(handle: &StoreHandle, dialect: &str, (event, table, when): (&str, &str, &str)) {
    let sql = match dialect {
        "sqlite" => vec![format!(
            "CREATE TRIGGER refused BEFORE {event} ON {table} {when} \
             BEGIN SELECT RAISE(ABORT, 'refused'); END"
        )],
        _ => vec![
            "CREATE FUNCTION refused() RETURNS trigger LANGUAGE plpgsql AS \
             $$ BEGIN RAISE EXCEPTION 'refused'; END $$"
                .to_owned(),
            format!(
                "CREATE TRIGGER refused BEFORE {event} ON {table} FOR EACH ROW {when} \
                 EXECUTE FUNCTION refused()"
            ),
        ],
    };
    for sql in sql {
        run_sql(handle, &sql);
    }
}

/// Drops what [`refuse`] made on `table`.
fn allow(handle: &StoreHandle, dialect: &str, table: &str) {
    if dialect == "sqlite" {
        run_sql(handle, "DROP TRIGGER refused");
    } else {
        run_sql(handle, &format!("DROP TRIGGER refused ON {table}"));
        run_sql(handle, "DROP FUNCTION refused()");
    }
}

fn run_sql(handle: &StoreHandle, sql: &str) {
    let done = handle.block_on(async { sqlx::query(sql).execute(handle.pool()).await });
    done.unwrap().unwrap();
}

/// The client's feed reads at any moment: an edge that is gone while its mark still holds, or the
/// other way round, was seen on `ws_board_contract` under load. Either half that cannot be written
/// keeps the other: written in two transactions, one of them would stay.
#[test]
fn a_dependency_goes_together_with_the_mark_it_made() {
    let halves = [
        ("DELETE", "task_blocks", ""),
        (
            "UPDATE",
            "queue_tasks",
            "WHEN (OLD.after_task IS NOT NULL AND NEW.after_task IS NULL)",
        ),
    ];
    for half in halves {
        for (dialect, handle, _keep) in dialect_handles() {
            let w = on(&handle, Arc::default());
            let (a, b) = (w.add("a", "one", None), w.add("a", "two", None));
            w.planned(&a);
            w.planned(&b);
            w.call("c1", "set_task_after", json!({"task": b, "after": a}))
                .unwrap();
            let first = w.queue.get(&a).unwrap().unwrap().unit.unwrap();
            w.units
                .set_state(&UnitId::new(first), UnitState::Done)
                .unwrap();
            w.advance();
            assert_eq!(w.blocks(&b), ["dependency"]);
            let edge_and_marks = || {
                let row = w.queue.get(&b).unwrap().unwrap();
                (row.task.after.clone(), row.blocks().len())
            };

            refuse(&handle, dialect, half);
            remove_dependency::run(&w.env(), &b).unwrap_err();
            assert_eq!(edge_and_marks(), (Some(a.clone()), 1), "{dialect} {half:?}");

            allow(&handle, dialect, half.1);
            remove_dependency::run(&w.env(), &b).unwrap();
            assert_eq!(edge_and_marks(), (None, 0), "{dialect} {half:?}");
        }
    }
}

/// Each edge alone is no cycle: the later call has to see the edge of the earlier one.
#[test]
fn two_edges_set_at_once_never_make_a_cycle() {
    for (dialect, handle, _keep) in dialect_handles() {
        let w = on(&handle, Arc::default());
        let (a, b) = (w.add("a", "one", None), w.add("a", "two", None));
        let other = on(&handle, w.units.clone());
        let units = w.units.units().unwrap();
        let reads = Reads {
            units: &units,
            selections: &Default::default(),
            registry: None,
            removed: None,
            lost: None,
            back: None,
            daemons: None,
            fresh: false,
            now: w.now,
        };
        let refused = std::thread::scope(|s| {
            let set = |board: &mut Loaded| {
                let call =
                    s.spawn(|| other.call("c1", "set_task_after", json!({"task": b, "after": a})));
                // Long enough for the other call to read the queue as it was.
                std::thread::sleep(std::time::Duration::from_millis(500));
                board.set_after(&a, Some(&b));
                call
            };
            w.queue.change(reads, set).unwrap().0.join().unwrap()
        });
        assert_eq!(refused.unwrap_err(), "dependency_cycle", "{dialect}");
        let after = |id: &str| w.queue.get(id).unwrap().unwrap().task.after;
        assert_eq!((after(&a), after(&b)), (Some(b.clone()), None), "{dialect}");
    }
}

#[test]
fn the_third_failure_asks_the_user_once_and_the_answer_starts_the_count_anew() {
    each(|w| {
        let task = w.add("a", "one", None);
        let (unit, monitor) = w.bounced(&task, "h1");
        for head in ["h2", "h3"] {
            reported(&w.env(), &unit, report_ms()).unwrap();
            w.read_at(&monitor, head, "t1", PrState::Open, Ci::Pending);
            w.read_at(&monitor, head, "t1", PrState::Open, Ci::Failing);
        }
        assert_eq!(w.blocks(&task), ["bounce_limit"], "and no open question");
        w.advance();
        boot(&w.env()).unwrap();
        let questions: Vec<(StoredMessage, MessageState)> = w
            .messages
            .list("c1")
            .unwrap()
            .into_iter()
            .filter(|(m, _)| m.message.kind == MessageKind::Question)
            .collect();
        let [(question, state)] = questions.as_slice() else {
            panic!("one question: {questions:?}");
        };
        assert!(state.escalated_at.is_some());
        assert_eq!(
            question.message.unit.as_ref(),
            Some(&unit),
            "the unit that `list_queue` names"
        );
        for head in ["h1", "h2", "h3"] {
            assert!(question.message.body.contains(head), "{question:?}");
        }
        let session = format!("s-{task}");
        assert_eq!(w.bodies("returned", Some(&session)).len(), 2);
        let request = question.message.request_id.as_str();
        let env = w.env();
        let menv = MessageEnv {
            messages: env.messages,
            units: env.units,
            now: w.now,
        };
        let coordinator = Caller::Coordinator {
            id: "c1".to_owned(),
            session: "cs".to_owned(),
        };
        let args = json!({"request_id": request, "text": "go on"}).to_string();
        let refused = serve_message(&env, &coordinator, "answer_question", &args).unwrap_err();
        assert_eq!(refused.code, "user_only");
        for place in ["Chat", "Needs you"] {
            assert!(refused.message.contains(place), "{refused:?}");
        }
        let args = json!({"request_id": request}).to_string();
        let (flagged, _) = serve_message(&env, &coordinator, "escalate_question", &args).unwrap();
        assert!(
            flagged["next"].as_str().unwrap().contains("Needs you"),
            "{flagged}"
        );
        let (inbox, _) = serve_message(&env, &coordinator, "read_inbox", "{}").unwrap();
        let listed = &inbox["questions"][0];
        assert_eq!(
            (&listed["user_only"], &listed["options"]),
            (&json!(true), &json!(["Go on"]))
        );
        assert!(listed["next"].as_str().unwrap().contains("Needs you"));
        let asked = ["c1".to_owned()];
        answer_question::by_user(&w.queue, &menv, &asked, request, "jo", Some("go on"), None)
            .unwrap();
        w.advance();
        let t = w.queue.get(&task).unwrap().unwrap();
        assert_eq!((t.bounces, t.blocks().len()), (0, 0));
        assert!(t.failure_log.is_empty());
        assert_eq!(w.phase(&task), "implement");
        let told = w.bodies("returned", Some(&session));
        assert_eq!(told.len(), 3, "now the worker goes on: {told:?}");
        assert_eq!(told[2]["prs"][0]["head"], "h3");
        let (_, state) = w.bounce_question();
        assert_eq!(state.dismissed_at, None, "an answered question stays");
        // The next failure counts from the start.
        reported(&w.env(), &unit, report_ms()).unwrap();
        w.read_at(&monitor, "h4", "t1", PrState::Open, Ci::Pending);
        w.read_at(&monitor, "h4", "t1", PrState::Open, Ci::Failing);
        assert_eq!(w.queue.get(&task).unwrap().unwrap().bounces, 1);
        assert_eq!(w.blocks(&task), Vec::<&str>::new());
    });
}

/// `delete_worktree` leaves a unit `stopped`: the item keeps its phase and its place (FR-036), and what
/// `list_queue` and the event name as its `unit` is enough to close it, as its session is listed no
/// more.
#[test]
fn an_item_whose_worker_was_stopped_ends_when_its_coordinator_closes_the_listed_unit() {
    each(|w| {
        let first = w.add("a", "one", None);
        let next = w.add("a", "two", Some(&first));
        let unit = w.start(&first);
        w.units
            .set_state(&UnitId::new(unit.clone()), UnitState::Stopped)
            .unwrap();
        w.advance();
        assert_eq!(w.phase(&first), "plan");
        assert_eq!(w.blocks(&first), ["worker_stopped"]);
        assert_eq!(w.blocks(&next), Vec::<&str>::new(), "it only waits");
        let told = w.bodies("item_blocked", None);
        assert_eq!(told[0]["task"]["unit"], json!(unit), "{told:?}");
        let before = w.queue.capacity().unwrap().of("c1");

        let env = w.env();
        let close = |id: &str| {
            let coordinator = Caller::Coordinator {
                id: id.to_owned(),
                session: "cs".to_owned(),
            };
            let args = json!({ "session": unit }).to_string();
            serve_message(&env, &coordinator, "close_unit", &args)
        };
        assert_eq!(close("c2").unwrap_err().code, "not_found");
        close("c1").unwrap();
        w.advance();
        assert_eq!(w.phase(&first), "failed");
        assert_eq!(w.blocks(&next), ["dependency"]);
        // One for the unit that ended, one for the place in PLAN.
        assert_eq!(w.queue.capacity().unwrap().of("c1"), before + 2);
    });
}

/// #2958: a unit end that opens no place in a phase still gives the next `capacity_free` a key of
/// its own, so a coordinator refused again after an acknowledged notice is told.
fn told_again_after(set_down: UnitState, end: impl Fn(&World, &str)) {
    each(|w| {
        let first = w.add("a", "one", None);
        w.add("a", "waits", None);
        let unit = w.start(&first);
        w.units
            .set_state(&UnitId::new(unit.clone()), set_down)
            .unwrap();
        settle(&w.env()).unwrap();
        let running = ["c1".to_owned()];
        let refused_and_emitted = || {
            // As the coordinator's refused `start_task` does.
            w.queue.forget_offers("c1").unwrap();
            w.queue.mark_capacity_refused("c1", w.now).unwrap();
            emit_capacity_free(&w.env(), &running, true).unwrap();
            w.events("capacity_free").len()
        };
        assert_eq!(refused_and_emitted(), 1);
        for (m, _) in w.messages.list("c1").unwrap() {
            let patch = StatePatch {
                acked_at: Some(w.now),
                ..Default::default()
            };
            w.messages.patch(&m.id, &patch).unwrap();
        }
        assert_eq!(refused_and_emitted(), 1, "no transition: nothing new");
        end(&w, &unit);
        settle(&w.env()).unwrap();
        assert_eq!(refused_and_emitted(), 2, "its worker's session ends");
        assert_eq!(refused_and_emitted(), 2, "not doubled while unread");
    });
}

#[test]
fn a_coordinator_refused_again_is_told_when_a_unit_closes_without_opening_a_phase_place() {
    // The item of a unit that reported done has ended: closing it moves nothing.
    told_again_after(UnitState::Done, |w, unit| {
        let coordinator = Caller::Coordinator {
            id: "c1".to_owned(),
            session: "cs".to_owned(),
        };
        let args = json!({ "session": unit }).to_string();
        serve_message(&w.env(), &coordinator, "close_unit", &args).unwrap();
    });
}

#[test]
fn a_coordinator_refused_again_is_told_when_a_worker_session_exits() {
    // Its item keeps its place in its phase (FR-036).
    told_again_after(UnitState::Running, |w, unit| {
        let units = w.units.units().unwrap();
        let ended = units.iter().find(|u| u.record.id.as_str() == unit).unwrap();
        let session = ended.session_id.clone().unwrap();
        assert_eq!(settle_ended(&w.env(), &[session]).unwrap(), [unit]);
    });
}

#[test]
fn a_blocked_item_is_told_once_per_cause_and_the_mark_goes_with_its_cause() {
    each(|w| {
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        let monitor = w.report(&task, 12);
        let unit = UnitId::new(unit);
        let told = || {
            let mut causes: Vec<String> = w
                .bodies("item_blocked", None)
                .iter()
                .map(|b| b["cause"].as_str().unwrap().to_owned())
                .collect();
            causes.sort();
            causes
        };
        for (state, cause) in [
            (UnitState::Failed, "worker_failed"),
            (UnitState::Stopped, "worker_stopped"),
        ] {
            w.units.set_state(&unit, state).unwrap();
            w.advance();
            w.advance();
            assert_eq!(w.blocks(&task), [cause]);
        }
        assert_eq!(told(), ["worker_failed", "worker_stopped"]);
        w.units.set_state(&unit, UnitState::Running).unwrap();
        w.advance();
        assert_eq!(w.blocks(&task), Vec::<&str>::new());
        w.read(&monitor, PrState::Closed, Ci::Passing);
        assert_eq!(w.blocks(&task), ["pr_closed"]);
        // It is still read, so one that is opened again counts.
        assert!(w.prs.open().unwrap().iter().any(|m| m.id == monitor));
        w.read(&monitor, PrState::Open, Ci::Pending);
        assert_eq!(w.blocks(&task), Vec::<&str>::new(), "opened again");
        // In the same second: no second event.
        w.read(&monitor, PrState::Closed, Ci::Passing);
        w.report(&task, 13);
        assert_eq!(w.blocks(&task), Vec::<&str>::new(), "a newer one is open");
        let lost = Projects {
            lost: Some([unit.as_str().to_owned()].into()),
            ..Projects::default()
        };
        advance(&w.env(), &lost).unwrap();
        w.advance();
        assert_eq!(w.blocks(&task), ["workspace_lost"]);
        boot(&w.env()).unwrap();
        assert_eq!(
            told(),
            [
                "pr_closed",
                "worker_failed",
                "worker_stopped",
                "workspace_lost"
            ]
        );
        // Its monitor ends with its unit.
        w.units.set_state(&unit, UnitState::Done).unwrap();
        w.advance();
        w.read(&monitor, PrState::Closed, Ci::Passing);
        assert!(!w.prs.open().unwrap().iter().any(|m| m.id == monitor));
        // A dependency that ended without its work: also for a task in TODO.
        let first = w.add("b", "dep", None);
        let next = w.add("b", "next", Some(&first));
        cancel_task::run(&w.env(), Asker::Coordinator("c1"), &first).unwrap();
        assert_eq!(w.blocks(&next), ["dependency"]);
        // A later change of the item is no second mark (M1 re-review, F2).
        w.call("c1", "reorder_task", json!({"task": next, "position": 0}))
            .unwrap();
        boot(&w.env()).unwrap();
        assert_eq!(told().iter().filter(|c| *c == "dependency").count(), 1);
    });
}

// Back to CI from the bounce limit (BUG-2936).

impl World {
    /// Brings `task` back until its failed checks block it; its unit and monitor.
    pub(super) fn at_the_bounce_limit(&self, task: &str) -> (String, String) {
        let (unit, monitor) = self.bounced(task, "h1");
        for head in ["h2", "h3"] {
            reported(&self.env(), &unit, report_ms()).unwrap();
            self.read_at(&monitor, head, "t1", PrState::Open, Ci::Pending);
            self.read_at(&monitor, head, "t1", PrState::Open, Ci::Failing);
        }
        assert_eq!(self.blocks(task), ["bounce_limit"]);
        (unit, monitor)
    }

    /// The runtime's one question to the user.
    pub(super) fn bounce_question(&self) -> (StoredMessage, MessageState) {
        let all = self.messages.list("c1").unwrap();
        let mut asked = all
            .into_iter()
            .filter(|(m, _)| m.message.event_type.as_deref() == Some("bounce_limit"));
        let one = asked.next().expect("a question");
        assert!(asked.next().is_none(), "one question");
        one
    }

    fn answered(&self, unit: &str) -> Value {
        report_answer(&self.env(), unit).unwrap().unwrap()
    }
}

#[test]
fn green_checks_of_a_new_report_lift_the_bounce_limit_and_close_its_question() {
    each(|w| {
        let task = w.add("a", "one", None);
        let (unit, monitor) = w.at_the_bounce_limit(&task);
        // Its checks run: the item stays, and the answer of `report_pr` says why.
        let at = report_ms();
        w.store_read(&monitor, PrDetails::default(), "h4", Ci::Pending);
        reported(&w.env(), &unit, at).unwrap();
        let answer = w.answered(&unit);
        assert_eq!(answer["phase"], "implement");
        assert_eq!(answer["blocks"], json!(["bounce_limit"]));
        let next = answer["next"].as_str().unwrap();
        assert!(next.contains("the user is asked"), "{next}");
        assert_eq!(w.bounce_question().1.dismissed_at, None);
        // Red again: the question still waits.
        w.read_at(&monitor, "h4", "t1", PrState::Open, Ci::Failing);
        assert_eq!(w.blocks(&task), ["bounce_limit"]);
        assert_eq!(w.bounce_question().1.dismissed_at, None);
        let told = w.events("returned").len();
        // Green: no answer of the user is needed.
        w.read_at(&monitor, "h5", "t1", PrState::Open, Ci::Passing);
        w.advance();
        let t = w.queue.get(&task).unwrap().unwrap();
        assert_eq!(
            (w.phase(&task).as_str(), t.bounces, w.blocks(&task)),
            ("review_ship", 0, vec![])
        );
        assert!(w.bounce_question().1.dismissed_at.is_some());
        // The coordinator hears that its user need not answer; once, also over a boot.
        let request = w.bounce_question().0.message.request_id;
        let closed = w.bodies("bounce_question_closed", None);
        assert_eq!(closed.len(), 1, "{closed:?}");
        assert_eq!(closed[0]["task"], json!(task));
        assert_eq!(closed[0]["request_id"], json!(request));
        boot(&w.env()).unwrap();
        assert_eq!(w.events("bounce_question_closed").len(), 1);
        assert_eq!(w.events("returned").len(), told, "nothing to fix");
        assert_eq!(w.answered(&unit)["blocks"], json!([]));
    });
}

#[test]
fn a_question_closed_untold_is_told_at_the_next_boot() {
    each(|w| {
        let task = w.add("a", "one", None);
        let (unit, monitor) = w.at_the_bounce_limit(&task);
        reported(&w.env(), &unit, report_ms()).unwrap();
        w.store_read(&monitor, PrDetails::default(), "h4", Ci::Passing);
        // The process ends between the change and its events.
        let units = w.units.units().unwrap();
        let reads = Reads {
            units: &units,
            selections: &Default::default(),
            registry: None,
            removed: None,
            lost: None,
            back: None,
            daemons: None,
            fresh: false,
            now: w.now,
        };
        let done = w.queue.advance(reads).unwrap();
        assert_eq!(done.questions_closed.len(), 1);
        assert!(w.events("bounce_question_closed").is_empty());
        boot(&w.env()).unwrap();
        assert_eq!(w.events("bounce_question_closed").len(), 1);
    });
}

#[test]
fn the_answer_to_a_report_of_merged_work_says_that_the_item_is_over() {
    each(|w| {
        let task = w.add("a", "one", None);
        let (unit, monitor) = w.at_the_bounce_limit(&task);
        // Merged on GitHub: the read made for the report ends the item.
        w.read_at(&monitor, "h3", "t1", PrState::Merged, Ci::Failing);
        reported(&w.env(), &unit, report_ms()).unwrap();
        assert_eq!(w.phase(&task), "handoff");
        let answer = w.answered(&unit);
        assert_eq!(answer["phase"], "handoff");
        assert_eq!(answer["blocks"], json!([]));
        let next = answer["next"].as_str().unwrap();
        assert!(next.contains("asks you for the hand-off"), "{next}");
        assert_eq!(w.events("bounce_question_closed").len(), 1);
    });
}

#[test]
fn a_green_item_that_waits_for_room_in_ci_is_not_told_to_fix_its_checks() {
    each(|w| {
        w.queue.set_kanban(limits(2, 2, 1, 10));
        let (task, other) = (w.add("a", "one", None), w.add("a", "two", None));
        let (unit, monitor) = w.at_the_bounce_limit(&task);
        w.planned(&other);
        w.report(&other, 13);
        assert_eq!(w.phase(&other), "ci");
        let told = w.events("returned").len();
        let at = report_ms();
        w.store_read(&monitor, PrDetails::default(), "h4", Ci::Passing);
        reported(&w.env(), &unit, at).unwrap();
        w.advance();
        assert_eq!(w.phase(&task), "implement");
        assert_eq!(w.blocks(&task), Vec::<&str>::new());
        assert!(w.bounce_question().1.dismissed_at.is_some());
        let answer = w.answered(&unit);
        assert_eq!(answer["waiting"], json!({"cause": "phase", "phase": "ci"}));
        // The next boot tells again what may have been missed: not this.
        boot(&w.env()).unwrap();
        assert_eq!(w.events("returned").len(), told, "its checks are green");
    });
}

#[test]
fn the_answer_to_a_report_names_what_blocks_the_item() {
    each(|w| {
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        let monitor = w.report(&task, 12);
        let next = |w: &World| w.answered(&unit)["next"].as_str().unwrap().to_owned();
        assert_eq!(w.answered(&unit)["phase"], "ci");
        assert!(next(&w).contains("end your turn"));
        w.message(MessageKind::Question, &unit, None, vec![]);
        w.advance();
        assert_eq!(w.answered(&unit)["blocks"], json!(["question"]));
        assert!(next(&w).contains("your question"), "{}", next(&w));
        assert!(!next(&w).contains("the user is asked"));
        w.read_at(&monitor, "h1", "", PrState::Closed, Ci::Unknown);
        assert_eq!(
            w.answered(&unit)["blocks"],
            json!(["question", "pr_closed"])
        );
        assert!(next(&w).contains("closed unmerged"), "{}", next(&w));
        assert!(report_answer(&w.env(), "no-unit").unwrap().is_none());
    });
}

// Holds and first marks in the store (#2956 FR-007).

pub(super) fn jaro() -> OrderedBy {
    OrderedBy::User {
        user: "u1".into(),
        name: "jaro".into(),
    }
}

impl World {
    /// The board's part of a tick after a resume. It sets the unit to run, parked, in the database, and
    /// the units of these tests are not there.
    fn advance_revived(&self, fresh: bool) {
        let mut units = self.units.units().unwrap();
        for unit in &mut units {
            unit.record.state = UnitState::Running;
            unit.parking.at = Some(self.now);
        }
        let reads = Reads {
            units: &units,
            selections: &BTreeMap::new(),
            registry: None,
            removed: None,
            lost: None,
            back: None,
            daemons: None,
            fresh,
            now: self.now,
        };
        self.queue.change(reads, |_| ()).unwrap();
    }

    pub(super) fn order<R>(&self, f: impl FnOnce(&mut Loaded) -> R) -> R {
        let units = self.units.units().unwrap();
        let reads = Reads {
            units: &units,
            selections: &BTreeMap::new(),
            registry: None,
            removed: None,
            lost: None,
            back: None,
            daemons: None,
            fresh: false,
            now: self.now,
        };
        self.queue.change(reads, f).unwrap().0
    }

    pub(super) fn stored(&self, task: &str) -> StoredTask {
        self.queue.get(task).unwrap().unwrap()
    }
}

fn slot(t: &StoredTask) -> Slot {
    match &t.place {
        ItemState::Open(open) => open.slot,
        ItemState::Ended(e) => panic!("{e:?}"),
    }
}

#[test]
fn a_hold_a_resume_and_a_mark_are_stored_with_who_gave_them() {
    each(|w| {
        let (a, b) = (w.add("a", "A", None), w.add("a", "B", None));
        w.start(&a);
        assert_eq!(slot(&w.stored(&a)), Slot::Taken);
        assert!(w.order(|board| board.hold(&a, &jaro(), Some(&b), 1_000)));
        let t = w.stored(&a);
        assert_eq!((slot(&t), t.orders), (Slot::OnHold, 1));
        let hold = t.hold.unwrap();
        assert_eq!((hold.at, hold.by), (1_000, jaro()));
        assert_eq!(hold.for_task.as_deref(), Some(b.as_str()));
        assert!(!t.hold_note.unwrap().cut_off);
        assert!(!w.order(|board| board.hold(&a, &jaro(), None, 1_000)));
        assert_eq!(w.stored(&a).orders, 1, "a second hold changes nothing");

        assert!(w.order(|board| board.resume(&a, 1_000)));
        let t = w.stored(&a);
        assert_eq!(slot(&t), Slot::AfterHold { since: 1_000 });
        assert_eq!((t.waits_since(), t.hold), (Some(1_000), None));

        let coordinator = OrderedBy::Coordinator {
            coordinator: "c1".into(),
        };
        w.order(|board| board.run_first(&b, &jaro(), 1_000));
        w.order(|board| board.run_first(&a, &coordinator, 1_000));
        let first = |id: &str| w.stored(id).first.map(|f| (f.order, f.at, f.by));
        assert_eq!(first(&b), Some((1, 1_000, jaro())));
        assert_eq!(first(&a), Some((2, 1_000, coordinator)));
        assert!(w.order(|board| board.clear_first(&b)));
        assert_eq!(first(&b), None);
        w.order(|board| board.hold(&a, &jaro(), None, 1_000));
        assert_eq!(first(&a), None, "a hold takes the mark away");
    });
}

#[test]
fn a_row_on_hold_with_a_slot_or_a_resume_is_refused() {
    for (_, handle, _keep) in dialect_handles() {
        let w = on(&handle, Arc::default());
        let a = w.add("a", "A", None);
        for broken in [
            "on_hold_at = 5, on_hold_by = '{\"coordinator\":\"c1\"}', holds_slot = 1",
            "on_hold_at = 5, on_hold_by = '{\"coordinator\":\"c1\"}', holds_slot = 0, resumed_at = 6",
            "on_hold_at = NULL, holds_slot = 1, resumed_at = 6",
        ] {
            let sql = format!("UPDATE queue_tasks SET {broken}");
            let done = handle.block_on(async { sqlx::query(&sql).execute(handle.pool()).await });
            done.unwrap().unwrap();
            assert!(w.queue.get(&a).is_err(), "{broken}");
        }
    }
}

#[test]
fn since_when_a_worker_is_dead_and_the_release_outlive_a_restart() {
    for (_, handle, _keep) in dialect_handles() {
        let w = on(&handle, Arc::default());
        let a = w.add("a", "A", None);
        w.start(&a);
        w.order(|loaded| {
            let item = loaded.board.items.iter_mut().find(|i| i.id == a).unwrap();
            item.dead_since = Some(700);
            item.open_mut().unwrap().slot = Slot::Released;
        });
        let again = on(&handle, Arc::default());
        for w in [&w, &again] {
            let t = w.stored(&a);
            assert_eq!((slot(&t), t.dead_since), (Slot::Released, Some(700)));
        }
        w.order(|loaded| {
            let item = loaded.board.items.iter_mut().find(|i| i.id == a).unwrap();
            item.enter(Phase::Todo, 1_000);
        });
        let t = again.stored(&a);
        assert_eq!((slot(&t), t.dead_since), (Slot::Taken, None));
    }
}

#[test]
fn the_slot_of_a_row_is_one_of_five_and_every_other_row_is_refused() {
    for (_, handle, _keep) in dialect_handles() {
        let w = on(&handle, Arc::default());
        let a = w.add("a", "A", None);
        for holds in [1, 0] {
            for on_hold in ["NULL", "5"] {
                for resumed in ["NULL", "6"] {
                    for released in [0, 1] {
                        let row = (holds, on_hold, resumed, released);
                        let want = match row {
                            (1, "NULL", "NULL", 0) => Some(Slot::Taken),
                            (0, "NULL", "NULL", 0) => Some(Slot::Paused),
                            (0, "5", "NULL", 0) => Some(Slot::OnHold),
                            (0, "NULL", "6", 0) => Some(Slot::AfterHold { since: 6 }),
                            (0, "NULL", "NULL", 1) => Some(Slot::Released),
                            _ => None,
                        };
                        let sql = format!(
                            "UPDATE queue_tasks SET holds_slot = {holds}, on_hold_at = {on_hold}, \
                             on_hold_by = '{{\"coordinator\":\"c1\"}}', resumed_at = {resumed}, \
                             slot_released = {released}"
                        );
                        let done = handle
                            .block_on(async { sqlx::query(&sql).execute(handle.pool()).await });
                        done.unwrap().unwrap();
                        let read = w.queue.get(&a).ok().flatten().map(|t| slot(&t));
                        assert_eq!(read, want, "{row:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_mark_that_a_held_task_gets_is_told_once_it_goes_on() {
    each(|mut w| {
        let a = w.add("a", "A", None);
        w.start(&a);
        w.order(|board| board.hold(&a, &jaro(), None, 1_000));
        let unit = w.stored(&a).unit.unwrap();
        w.message(MessageKind::Question, &unit, None, vec![]);
        w.now = 1_010;
        w.advance();
        assert_eq!(w.row(&a)["blocks"], json!(["question"]));
        assert!(w.events("item_blocked").is_empty());
        w.now = 1_020;
        w.order(|board| board.resume(&a, 1_020));
        assert_eq!(slot(&w.stored(&a)), Slot::AfterHold { since: 1_020 });
    });
}

// The orders of a user and of a coordinator (#2956 FR-001, FR-011, FR-023, FR-024).

fn crew() -> OrderedBy {
    OrderedBy::Coordinator {
        coordinator: "c1".into(),
    }
}

impl World {
    /// The audit log: who did what to which task.
    pub(super) fn audited(&self) -> Vec<Vec<String>> {
        let sql = "SELECT actor, action, target FROM audit_log ORDER BY seq";
        text_rows(&self.db, sql)
    }

    /// The details of the audit log's entries.
    pub(super) fn audit_details(&self) -> Vec<Vec<String>> {
        text_rows(&self.db, "SELECT detail FROM audit_log ORDER BY seq")
    }
}

#[test]
fn an_order_is_stored_with_its_event_and_its_audit_entry() {
    each(|w| {
        let a = w.add("a", "A", None);
        w.start(&a);
        // Quiet: the coordinator reads it the next time that something wakes it.
        assert_eq!(hold_task::run(&w.env(), &jaro(), &a).unwrap(), []);
        let told = format!("task_on_hold:{a}:1");
        assert_eq!(w.events("task_on_hold"), [(None, told)]);
        // A hold of a held task and a resume of one that is not held say and store nothing.
        assert_eq!(hold_task::run(&w.env(), &jaro(), &a).unwrap(), []);
        resume_task::run(&w.env(), &jaro(), &a).unwrap();
        resume_task::run(&w.env(), &jaro(), &a).unwrap();
        assert_eq!(w.events("task_on_hold").len(), 1);
        let told = format!("task_resumed:{a}:2");
        assert_eq!(w.events("task_resumed"), [(None, told)]);
        // What the coordinator ordered itself is audited and not told.
        hold_task::run(&w.env(), &crew(), &a).unwrap();
        assert_eq!(w.events("task_on_hold").len(), 1);
        let entry = |who: &str, what: &str| vec![who.to_owned(), what.to_owned(), a.clone()];
        let all = [
            entry("u1", "task.hold"),
            entry("u1", "task.resume"),
            entry("coordinator:c1", "task.hold"),
        ];
        assert_eq!(w.audited(), all);
    });
}

#[test]
fn an_order_for_a_task_that_is_over_or_unknown_is_refused() {
    each(|w| {
        let a = w.add("a", "A", None);
        cancel_task::run(&w.env(), Asker::Coordinator("c1"), &a).unwrap();
        for order in [hold_task::run, resume_task::run] {
            let refused = |task: &str| order(&w.env(), &jaro(), task).unwrap_err().code;
            assert_eq!(refused(&a), "task_finished");
            assert_eq!(refused("nope"), "not_found");
        }
        assert_eq!(w.audited(), Vec::<Vec<String>>::new());
    });
}

#[test]
fn a_hold_frees_the_phase_for_the_next_and_two_at_once_are_one_order() {
    each(|w| {
        w.queue.set_kanban(limits(1, 1, 1, 1));
        let (a, b) = (w.add("a", "A", None), w.add("a", "B", None));
        w.start(&a);
        let refused = claim(&w.env(), "c1", &["a".to_owned()], &b, false).unwrap_err();
        assert_eq!(refused.code, "no_capacity");
        std::thread::scope(|s| {
            for _ in 0..2 {
                s.spawn(|| hold_task::run(&w.env(), &jaro(), &a).unwrap());
            }
        });
        assert_eq!(w.stored(&a).orders, 1);
        assert_eq!(w.events("task_on_hold").len(), 1);
        w.start(&b);
        // Its place is taken: the resumed task waits, with the time it asked.
        resume_task::run(&w.env(), &jaro(), &a).unwrap();
        assert_eq!(slot(&w.stored(&a)), Slot::AfterHold { since: 1_000 });
        assert_eq!(slot(&w.stored(&b)), Slot::Taken);
    });
}

// The host room of a board transaction (#2956 T016, research R5).

fn facts(workers: u64, live: u64) -> DaemonFacts {
    DaemonFacts {
        memory: None,
        live_workers: live,
        live_coordinators: 0,
        worker_cap: Some(workers),
        memory_floor_mib: None,
        load_limit: 1.0,
        load1: None,
        cores: 1,
        git_author: false,
        measured: Default::default(),
        worker: Default::default(),
    }
}

impl World {
    /// The last look: `d1` takes `workers`, `live` run on it and `held` starts are on their way.
    fn saw(&self, workers: u64, live: u64, held: u32) -> Look {
        let machine = Machine {
            facts: Some(facts(workers, live)),
            held,
        };
        let look = Look {
            machines: [("d1".to_owned(), machine)].into(),
            takes: [("a".to_owned(), ["d1".to_owned()].into())].into(),
            ..Look::default()
        };
        self.queue.saw(look.clone());
        look
    }

    fn rooms(&self) -> Rooms {
        let units = self.units.units().unwrap();
        self.queue.board(&units).unwrap().board.rooms.unwrap()
    }

    fn first_room(&self, task: &str) -> FirstRoom {
        let units = self.units.units().unwrap();
        let board = self.queue.board(&units).unwrap();
        holds::first_room(task, &board, &Default::default()).unwrap()
    }

    fn pod(&self, unit: &str, task: Option<&str>, state: WorkerState) {
        self.pod_at(unit, task, state, PodAt::Present);
    }

    fn pod_at(&self, unit: &str, task: Option<&str>, state: WorkerState, pod: PodAt) {
        let start = Accepted {
            unit: unit.to_owned(),
            coordinator: "c1".to_owned(),
            project: "a".to_owned(),
            branch: format!("feat/{unit}"),
            worktree: unit.to_owned(),
            task: task.map(str::to_owned),
            start_id: format!("start-{unit}"),
            has_prompt: true,
            session: Default::default(),
        };
        let row = WorkerRecord {
            state,
            pod,
            ..WorkerRecord::accepted(start, 200)
        };
        let store = SqlWorkerPodStore::new(self.db.clone(), TenantId::default());
        let inserted = store.insert(&row, &pods_for(9)).unwrap();
        assert_eq!(inserted, Inserted::Done);
    }
}

fn pods_for(limit: u32) -> Cluster {
    Cluster {
        limit,
        ..Cluster::default()
    }
}

fn d1() -> Pool {
    Pool::Machine("d1".into())
}

#[test]
fn the_room_of_a_machine_is_read_from_the_look_and_the_units_of_the_transaction() {
    each(|w| {
        w.queue.set_kanban(limits(5, 5, 6, 10));
        let units = w.units.units().unwrap();
        assert_eq!(w.queue.board(&units).unwrap().board.rooms, None, "no look");
        let (one, two) = (w.add("a", "one", None), w.add("a", "two", None));
        w.start(&one);
        w.saw(4, 0, 1);
        let rooms = w.rooms();
        assert!(!rooms.fresh);
        // The daemon has not reported the worker yet, and one more start holds a reservation.
        assert_eq!(rooms.pools[&d1()].free, 2);
        assert_eq!(rooms.pools[&d1()].holders, [one.clone()].into());
        assert_eq!(rooms.needs[&one], HostNeed::Has);
        assert_eq!(rooms.needs[&two], HostNeed::OneOf([d1()].into()));
        // A start after the look counts at once.
        w.start(&two);
        assert_eq!(w.rooms().pools[&d1()].free, 1);
        // What a user started there is not on the board.
        w.saw(4, 4, 0);
        let room = w.rooms().pools[&d1()].clone();
        assert_eq!(room.free, 0);
        assert_eq!(room.outside, [Outside::UserSessions].into());
        // The place of a held worker comes back once its session ended.
        w.order(|b| assert!(b.hold(&one, &jaro(), None, w.now)));
        assert_eq!(w.rooms().pools[&d1()].leaving, 1);
        // A machine that does not answer gives nothing, and nothing is started there.
        let three = w.add("a", "three", None);
        w.queue.saw(Look {
            takes: [("a".to_owned(), ["d1".to_owned()].into())].into(),
            ..Look::default()
        });
        let rooms = w.rooms();
        assert_eq!(rooms.needs[&two], HostNeed::Unreachable);
        assert_eq!(rooms.needs[&three], HostNeed::Unreachable);
        assert!(rooms.pools.is_empty());
    });
}

/// FR-019, the scenario `all_pods_taken`: a hold makes room for a pod, of a worker that runs (#2968) as of
/// one that is still starting.
#[test]
fn a_worker_that_runs_or_starts_makes_room_for_a_pod() {
    each(|w| {
        w.queue.set_kanban(limits(5, 5, 6, 10));
        w.projects.ensure("a", "d1", "/a").unwrap();
        let [one, two, first] = ["1", "2", "3"].map(|t| w.add("a", t, None));
        for task in [&one, &two] {
            w.start(task);
        }
        w.queue.saw(Look {
            own_pods: true,
            cluster: Some(pods_for(2)),
            ..Look::default()
        });
        let frees = |room: &FirstRoom| {
            let pods = room.full.iter().map(|f| (f.room.clone(), f.short));
            assert_eq!(pods.collect::<Vec<_>>(), [(RoomKind::Pods, 1)]);
            let takers = room.takers.iter();
            takers
                .map(|t| (t.task.clone(), t.frees.clone()))
                .collect::<BTreeMap<_, _>>()
        };
        w.pod("p1", Some(&one), WorkerState::Running);
        w.pod("p2", Some(&two), WorkerState::Running);
        let each = [(one.clone(), vec![0]), (two.clone(), vec![0])];
        assert_eq!(frees(&w.first_room(&first)), each.into());
    });
    each(|w| {
        w.queue.set_kanban(limits(5, 5, 6, 10));
        w.projects.ensure("a", "d1", "/a").unwrap();
        let [one, first] = ["1", "2"].map(|t| w.add("a", t, None));
        w.start(&one);
        w.queue.saw(Look {
            own_pods: true,
            cluster: Some(pods_for(1)),
            ..Look::default()
        });
        w.pod("p1", Some(&one), WorkerState::Starting);
        let room = w.first_room(&first);
        assert_eq!(room.takers[0].frees, [0], "{room:?}");
    });
}

#[test]
fn a_resumed_task_takes_its_slot_and_its_place_together_in_the_tick_alone() {
    each(|w| {
        let task = w.add("a", "one", None);
        let unit = w.start(&task);
        w.saw(1, 0, 0);
        w.order(|b| assert!(b.hold(&task, &jaro(), None, w.now)));
        w.units
            .set_state(&UnitId::new(unit), UnitState::Failed)
            .unwrap();
        w.order(|b| assert!(b.resume(&task, 2_000)));
        let waits = Slot::AfterHold { since: 2_000 };
        assert_eq!(slot(&w.stored(&task)), waits);
        w.advance_revived(false);
        assert_eq!(slot(&w.stored(&task)), waits, "the look is not of this run");
        w.saw(1, 1, 0);
        w.advance_revived(true);
        assert_eq!(slot(&w.stored(&task)), waits, "the machine is full");
        w.saw(1, 0, 0);
        w.advance_revived(true);
        assert_eq!(slot(&w.stored(&task)), Slot::Taken);
    });
}

/// FR-018, FR-031: a start that was accepted while its task was put on hold is ended, so its place comes
/// back and a first task keeps it.
#[test]
fn the_place_of_a_held_task_whose_pod_still_starts_is_kept_for_a_first_task() {
    each(|w| {
        w.queue.set_kanban(limits(5, 5, 6, 10));
        w.projects.ensure("a", "d1", "/a").unwrap();
        let [held, first] = ["Held", "First"].map(|t| w.add("a", t, None));
        w.start(&held);
        w.order(|b| assert!(b.hold(&held, &jaro(), None, w.now)));
        w.pod("p1", Some(&held), WorkerState::Starting);
        w.queue.saw(Look {
            own_pods: true,
            cluster: Some(pods_for(1)),
            ..Look::default()
        });
        w.runs("c1");
        w.first(&first);
        let pods = w.rooms().pools[&Pool::Pods].clone();
        assert_eq!((pods.free, pods.leaving), (0, 1));
        assert!(pods.holders.is_empty());
        let kept = kept_host_room(&w.env(), None).unwrap();
        assert_eq!(kept.get(&Pool::Pods).map(String::as_str), Some("First"));
    });
}

/// #2968 FR-007: a look that read the cluster while a pod was still there may end while who takes the
/// place of that pod asks whom it is kept for. The first task keeps it all the same.
#[test]
fn a_look_from_before_a_pod_went_does_not_hide_the_first_task() {
    each(|w| {
        w.queue.set_kanban(limits(5, 5, 6, 10));
        w.projects.ensure("a", "d1", "/a").unwrap();
        let first = w.add("a", "First", None);
        w.runs("c1");
        w.first(&first);
        let before = Look {
            own_pods: true,
            cluster: Some(Cluster {
                instances: ["gone".to_owned()].into(),
                ..pods_for(1)
            }),
            ..Look::default()
        };
        w.queue.saw(before.clone());
        let mut looks = Some(before);
        let kept = w.queue.with_cluster(&pods_for(1), || {
            if let Some(look) = looks.take() {
                w.queue.saw(look);
            }
            kept_host_room(&w.env(), None).unwrap()
        });
        let kept = kept.unwrap();
        assert_eq!(kept.get(&Pool::Pods).map(String::as_str), Some("First"));
    });
}

#[test]
fn the_places_for_pods_are_counted_from_the_rows_of_the_transaction() {
    each(|w| {
        w.queue.set_kanban(limits(5, 5, 6, 10));
        w.projects.ensure("a", "d1", "/a").unwrap();
        let [starts, runs, held, waits] = ["1", "2", "3", "4"].map(|t| w.add("a", t, None));
        // Its unit is written once its worker runs.
        claim(&w.env(), "c1", &["a".to_owned()], &starts, false).unwrap();
        for task in [&runs, &held] {
            w.start(task);
        }
        let look = |cluster| {
            w.queue.saw(Look {
                own_pods: true,
                cluster,
                ..Look::default()
            });
        };
        look(None);
        assert_eq!(
            w.rooms().needs.get(&waits),
            None,
            "the cluster was not read"
        );
        look(Some(pods_for(6)));
        assert_eq!(w.rooms().pools[&Pool::Pods].free, 6);
        w.pod("p1", Some(&starts), WorkerState::Starting);
        w.pod("p2", Some(&runs), WorkerState::Running);
        w.pod("p3", Some(&held), WorkerState::Running);
        w.pod("p4", None, WorkerState::Releasing);
        w.pod("p5", None, WorkerState::Kept);
        w.order(|b| assert!(b.hold(&held, &jaro(), None, w.now)));
        let rooms = w.rooms();
        assert_eq!(rooms.needs[&waits], HostNeed::OneOf([Pool::Pods].into()));
        // The pod of one that starts is there, or comes (#2968).
        assert_eq!(rooms.needs[&starts], HostNeed::Has);
        assert!(!rooms.coordinator_waits);
        let pods = &rooms.pools[&Pool::Pods];
        // The kept one and the held one give their pods back (#2968).
        assert_eq!((pods.free, pods.leaving), (1, 3));
        assert_eq!(pods.holders, [starts.clone(), runs].into());
        assert!(pods.outside.is_empty());
    });
}

// Run one task first (#2956 FR-015, FR-019, FR-020, FR-023, FR-024).

fn first_order(t: &StoredTask) -> Option<u64> {
    t.first.as_ref().map(|f| f.order)
}

#[test]
fn run_first_holds_the_picked_tasks_and_marks_the_chosen_one_in_one_step() {
    each(|w| {
        w.queue.set_kanban(limits(1, 5, 5, 5));
        let [a, b, c, gone] = ["A", "B", "C", "D"].map(|t| w.add("a", t, None));
        w.start(&a);
        cancel_task::run(&w.env(), Asker::Coordinator("c1"), &gone).unwrap();
        let picks = [a.clone(), gone.clone(), "unknown".to_owned()];
        run_task_first::run(&w.env(), &jaro(), &c, &picks).unwrap();
        let held = w.stored(&a);
        assert_eq!(slot(&held), Slot::OnHold);
        assert_eq!(held.hold.unwrap().for_task.as_deref(), Some(&*c));
        assert!(w.stored(&b).hold.is_none() && w.stored(&b).first.is_none());
        assert_eq!(first_order(&w.stored(&c)), Some(1));
        // Each coordinator has one message about each of its tasks, and the first names what was held.
        let told = w.bodies("task_first", None);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0]["task"], *c);
        assert_eq!(told[0]["held"], json!([{"task": a, "title": "A"}]));
        assert_eq!(w.events("task_on_hold").len(), 1);
        let entry = |what: &str, on: &str| vec!["u1".to_owned(), what.to_owned(), on.to_owned()];
        let audited = [entry("task.hold", &a), entry("task.first", &c)];
        assert_eq!(w.audited(), audited);
        let details = text_rows(&w.db, "SELECT detail FROM audit_log ORDER BY seq");
        assert_eq!(details[0], [format!("for={c}")]);

        // Marked again it is the last one marked; the coordinator hears of no order of its own.
        run_task_first::run(&w.env(), &crew(), &b, &[]).unwrap();
        run_task_first::run(&w.env(), &crew(), &c, &[]).unwrap();
        let orders = [&b, &c].map(|t| first_order(&w.stored(t)));
        assert_eq!(orders, [Some(2), Some(3)]);
        assert_eq!(w.bodies("task_first", None).len(), 1);

        // On a task on hold it takes the hold away.
        run_task_first::run(&w.env(), &jaro(), &a, &[]).unwrap();
        let a = w.stored(&a);
        assert!(a.hold.is_none() && a.first.is_some());
    });
}

#[test]
fn run_first_refuses_what_it_cannot_hold_and_changes_nothing() {
    each(|w| {
        let a = w.add("a", "A", None);
        let b = w.add("a", "B", Some(&a));
        let c = w.add("a", "C", Some(&b));
        let refused = |task: &str, hold: &[String]| {
            let refused = run_task_first::run(&w.env(), &jaro(), task, hold);
            refused.unwrap_err().code
        };
        assert_eq!(refused(&c, std::slice::from_ref(&a)), "held_dependency");
        assert_eq!(refused(&c, std::slice::from_ref(&c)), "invalid_argument");
        assert_eq!(refused(&c, &vec!["x".to_owned(); 201]), "invalid_argument");
        assert_eq!(refused("nope", &[]), "not_found");
        assert_eq!(w.audited(), Vec::<Vec<String>>::new());

        // What cannot be stored whole is not stored at all.
        let d = w.add("a", "D", None);
        text_rows(&w.db, "ALTER TABLE audit_log RENAME TO gone");
        assert_eq!(refused(&c, std::slice::from_ref(&d)), "internal");
        text_rows(&w.db, "ALTER TABLE gone RENAME TO audit_log");
        assert!(w.stored(&d).hold.is_none() && w.stored(&c).first.is_none());
        assert!(w.events("task_first").is_empty());

        cancel_task::run(&w.env(), Asker::Coordinator("c1"), &a).unwrap();
        for order in [
            clear_task_first::run,
            |env: &QueueEnv<'_>, by: &OrderedBy, id: &str| run_task_first::run(env, by, id, &[]),
        ] {
            assert_eq!(
                order(&w.env(), &jaro(), &a).unwrap_err().code,
                "task_finished"
            );
        }
    });
}

/// FR-016: the mark is the person's word that a start that failed is to be tried again.
#[test]
fn run_first_forgets_a_failed_start() {
    each(|w| {
        let a = w.add("a", "A", None);
        let failed =
            "UPDATE queue_tasks SET auto_start_held = 1, last_start = 'failed', start_cause = 'x'";
        text_rows(&w.db, failed);
        assert_eq!(w.stored(&a).start_cause.as_deref(), Some("x"));
        run_task_first::run(&w.env(), &jaro(), &a, &[]).unwrap();
        let a = w.stored(&a);
        assert!(!a.held && a.last_start.is_none() && a.start_cause.is_none());
    });
}

/// FR-023: when a first task is over, or loses its mark, each coordinator hears once of its tasks that
/// are still on hold for it.
#[test]
fn what_is_still_on_hold_for_a_first_task_is_told_once_it_is_over() {
    for lose in ["clears", "holds", "ends"] {
        each(|w| {
            let [first, a, b, c, other] = ["F", "A", "B", "C", "O"].map(|t| w.add("a", t, None));
            text_rows(
                &w.db,
                &format!("UPDATE queue_tasks SET coordinator_id = 'c2' WHERE id = '{c}'"),
            );
            hold_task::run(&w.env(), &jaro(), &other).unwrap();
            let picks = [a.clone(), b.clone(), c.clone()];
            run_task_first::run(&w.env(), &jaro(), &first, &picks).unwrap();
            resume_task::run(&w.env(), &jaro(), &b).unwrap();
            assert!(w.bodies("still_on_hold", None).is_empty());
            match lose {
                "clears" => clear_task_first::run(&w.env(), &jaro(), &first).map(|_| ()),
                "holds" => hold_task::run(&w.env(), &jaro(), &first).map(|_| ()),
                _ => cancel_task::run(&w.env(), Asker::Coordinator("c1"), &first).map(|_| ()),
            }
            .unwrap();
            let told = w.bodies("still_on_hold", None);
            assert_eq!(told.len(), 1, "{lose}");
            assert_eq!(told[0]["first"]["task"], *first);
            assert_eq!(told[0]["tasks"][0]["task"], *a);
            assert_eq!(told[0]["tasks"].as_array().unwrap().len(), 1);
            let of_c2 = w.messages.list("c2").unwrap();
            let still =
                |m: &StoredMessage| m.message.event_type.as_deref() == Some("still_on_hold");
            assert_eq!(of_c2.iter().filter(|(m, _)| still(m)).count(), 1);
            advance(&w.env(), &Projects::default()).unwrap();
            assert_eq!(w.bodies("still_on_hold", None).len(), 1);
            assert_eq!(slot(&w.stored(&a)), Slot::OnHold, "nothing resumes it");
            let removed = w.events("task_first_removed").len();
            assert_eq!(removed, usize::from(lose == "clears"));
        });
    }
}

// Starting a first task, and the room kept for it (#2956 FR-016, FR-017).

impl World {
    /// `coordinator`'s session runs.
    fn runs(&self, coordinator: &str) {
        let sql = format!(
            "INSERT INTO coordinators (tenant_id, id) SELECT tenant_id, '{coordinator}' \
             FROM queue_tasks LIMIT 1"
        );
        let made = async { sqlx::query(&sql).execute(self.db.pool()).await };
        self.db.block_on(made).unwrap().unwrap();
        let row = RuntimeRow {
            coordinator: coordinator.to_owned(),
            placement: Placement::None,
            state: PodState::Running,
            cause: None,
            cause_detail: None,
            instance: None,
            attempts: 0,
            series_started_at: 100,
            running_since: Some(101),
            session: Some(format!("{coordinator}-session")),
            last_briefing: None,
            unlinked_since: None,
            updated_at: 101,
        };
        let store = SqlCoordinatorRuntimeStore::new(self.db.clone(), TenantId::default());
        store.put(&row).unwrap();
    }

    fn first(&self, task: &str) {
        run_task_first::run(&self.env(), &jaro(), task, &[]).unwrap();
    }

    fn next_first(&self) -> Option<String> {
        let next = first_start_next(&self.env(), &running()).unwrap();
        next.map(|start| start.task)
    }
}

#[test]
fn the_task_marked_last_starts_first_with_auto_start_off_and_past_its_wait_cap() {
    each(|w| {
        w.queue.set_kanban(limits(2, 2, 6, 10));
        let [a, b, c] = ["A", "B", "C"].map(|t| w.add("a", t, None));
        assert_eq!(w.next_first(), None, "none is marked");
        w.first(&b);
        w.first(&c);
        assert_eq!(first_start_next(&w.env(), &[]).unwrap(), None);
        assert_eq!(w.next_first().as_deref(), Some(&*c));
        assert_eq!(next(&w), None, "auto-start is off, and leaves them out");
        w.start(&c);
        assert_eq!(w.next_first().as_deref(), Some(&*b));
        // A cap on what waits in PLAN is auto-start's own rule.
        let mut rules = auto(0);
        rules.limits.plan = 2;
        w.queue.set_kanban(rules);
        assert_eq!(w.next_first().as_deref(), Some(&*b));
        assert!(w.stored(&a).unit.is_none());
    });
}

#[test]
fn a_failed_start_of_a_first_task_is_told_once_and_tried_again_after_a_mark() {
    each(|w| {
        let a = w.add("a", "A", None);
        w.first(&a);
        let refused = CoordinatorCallError::new("internal", "no daemon took it");
        for _ in 0..2 {
            tell_auto_start(&w.env(), &w.stored(&a), Err(&refused)).unwrap();
        }
        let told = w.bodies("auto_start_failed", None);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0]["first"], true);
        assert_eq!(w.next_first(), None);
        w.first(&a);
        assert_eq!(w.next_first().as_deref(), Some(&*a));
        tell_auto_start(&w.env(), &w.stored(&a), Err(&refused)).unwrap();
        assert_eq!(w.bodies("auto_start_failed", None).len(), 2);
        w.first(&a);
        tell_auto_start(&w.env(), &w.stored(&a), Ok("unit-1")).unwrap();
        assert_eq!(w.bodies("auto_started", None)[0]["first"], true);
    });
}

/// Nobody else gets the place that a first task waits for, and nobody is told that there is one.
#[test]
fn a_place_that_is_kept_is_refused_and_announced_to_nobody() {
    each(|w| {
        w.queue.set_kanban(limits(1, 2, 6, 10));
        w.saw(5, 0, 0);
        let [has, first, other] = ["Has", "First", "Other"].map(|t| w.add("a", t, None));
        w.runs("c1");
        let unit = w.start(&has);
        w.first(&first);
        let start = |task: &str| claim(&w.env(), "c1", &["a".to_owned()], task, false);
        assert_eq!(start(&other).unwrap_err().code, "no_capacity");
        record_plan(&w.env(), &unit, "plan").unwrap();
        let refused = start(&other).unwrap_err();
        assert_eq!(refused.code, "kept_for_first");
        assert!(refused.message.contains("First"), "{}", refused.message);
        emit_capacity_free(&w.env(), &running(), true).unwrap();
        let free = w.bodies("capacity_free", None);
        let named = |b: &Value| {
            b["tasks"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["id"] == *other)
        };
        assert!(!free.iter().any(named), "{free:?}");
        assert_eq!(
            w.next_first().as_deref(),
            Some(&*first),
            "kept until it starts"
        );
        start(&first).unwrap();
    });
}

#[test]
fn the_last_place_of_a_machine_is_kept_for_a_first_task() {
    each(|w| {
        w.queue.set_kanban(limits(5, 5, 6, 10));
        let [has, first] = ["Has", "First"].map(|t| w.add("a", t, None));
        w.runs("c1");
        w.start(&has);
        w.saw(2, 1, 0);
        let kept = |task: Option<&str>| kept_host_room(&w.env(), task).unwrap();
        assert!(kept(None).is_empty());
        w.first(&first);
        let machine = Pool::Machine("d1".to_owned());
        assert_eq!(kept(None).get(&machine).map(String::as_str), Some("First"));
        assert!(kept(Some(&first)).is_empty(), "it is its own");
        w.saw(3, 1, 0);
        assert!(kept(None).is_empty(), "there is another place");
    });
}

/// FR-031: the start in a pod ends with the hold, in the same transaction, and nothing else does.
#[test]
fn a_hold_ends_the_start_of_its_task_in_a_pod_and_of_no_other() {
    each(|w| {
        w.queue.set_kanban(limits(5, 5, 6, 10));
        w.projects.ensure("a", "d1", "/a").unwrap();
        let ids = ["A", "B"].map(|t| w.add("a", t, None));
        let selection = ["a".to_owned()];
        for (task, unit) in ids.iter().zip(["u1", "u2"]) {
            claim(&w.env(), "c1", &selection, task, false).unwrap();
            w.pod(unit, Some(task), WorkerState::Starting);
        }
        hold_task::run(&w.env(), &jaro(), &ids[0]).unwrap();
        let pods = SqlWorkerPodStore::new(w.db.clone(), TenantId::default());
        let states = || ["u1", "u2"].map(|u| pods.get(u).unwrap().unwrap().state);
        assert_eq!(states(), [WorkerState::Releasing, WorkerState::Starting]);
        let held = w.stored(&ids[0]);
        assert!(held.on_hold() && held.place_in(Phase::Todo));
        let cause = "SELECT cause FROM board_moves ORDER BY seq";
        let last = text_rows(&w.db, cause).pop().unwrap();
        assert_eq!(last, ["held_at_start"]);
        // On a shared machine the task keeps its phase: its start is over in seconds.
        let c = w.add("a", "C", None);
        claim(&w.env(), "c1", &selection, &c, false).unwrap();
        hold_task::run(&w.env(), &jaro(), &c).unwrap();
        assert!(w.stored(&c).place_in(Phase::Plan));
    });
}

// The coordinator's tools (contracts/agent-tools.md).

#[test]
fn a_coordinator_holds_resumes_and_marks_its_own_tasks_only() {
    each(|w| {
        w.queue.set_kanban(limits(1, 2, 6, 10));
        let [a, b] = ["A", "B"].map(|t| w.add("a", t, None));
        w.start(&a);
        let held = w.call("c1", "hold_task", json!({"task": a})).unwrap();
        assert_eq!(held["on_hold"]["since"], 1_000, "{held}");
        assert_eq!(held["on_hold"]["by"], "you");
        assert_eq!(held["waits_for_room"], false);
        let listed = w.call("c1", "list_queue", json!({})).unwrap();
        let phase = |name: &str| listed["boards"][0]["phases"][name].clone();
        if listed["boards"][0].is_object() {
            assert_eq!(
                (&phase("plan")["n"], &phase("plan")["on_hold"]),
                (&json!(0), &json!(1))
            );
        }
        w.start(&b);
        let back = w.call("c1", "resume_task", json!({"task": a})).unwrap();
        assert_eq!(back["on_hold"], Value::Null);
        assert_eq!(back["waits_for_room"], true, "{back}");
        for event in ["task_on_hold", "task_resumed"] {
            assert!(w.bodies(event, None).is_empty(), "its own call is no news");
        }

        let marked = w.call("c1", "run_task_first", json!({"task": a, "hold": []}));
        assert_eq!(marked.unwrap()["task"]["first"]["place"], 1);
        let cleared = w.call("c1", "clear_task_first", json!({"task": a}));
        assert_eq!(cleared.unwrap()["first"], Value::Null);

        for tool in [
            "hold_task",
            "resume_task",
            "run_task_first",
            "clear_task_first",
        ] {
            let foreign = w.call("c2", tool, json!({"task": a})).unwrap_err();
            assert_eq!(foreign, "unknown_task", "{tool}");
        }
        let foreign = json!({"task": a, "hold": ["no-such-task"]});
        let foreign = w.call("c1", "run_task_first", foreign).unwrap_err();
        assert_eq!(foreign, "unknown_task");
        let c = w.add("a", "C", None);
        w.call("c1", "cancel_task", json!({"task": c})).unwrap();
        for tool in [
            "hold_task",
            "resume_task",
            "run_task_first",
            "clear_task_first",
        ] {
            let over = w.call("c1", tool, json!({"task": c})).unwrap_err();
            assert_eq!(over, "task_finished", "{tool}");
        }
    });
}

#[test]
fn run_task_first_without_room_changes_nothing_and_asks_whom_to_hold() {
    each(|w| {
        w.queue.set_kanban(limits(2, 2, 6, 10));
        let mine = w.add("a", "Mine", None);
        w.start(&mine);
        let theirs = {
            let args = json!({"project": "a", "title": "Theirs", "brief": "go"});
            let made = w.call("c2", "enqueue_task", args).unwrap();
            made["id"].as_str().unwrap().to_owned()
        };
        w.start(&theirs);
        let first = w.add("a", "First", None);
        let asked = w
            .call("c1", "run_task_first", json!({"task": first}))
            .unwrap();
        assert_eq!(asked["needs_choice"], true, "{asked}");
        assert!(w.stored(&first).first.is_none());
        let room = &asked["room"];
        assert_eq!(room["full"][0]["room"]["phase"], "plan");
        let tasks = room["tasks"].as_array().unwrap();
        assert_eq!((tasks.len(), &tasks[0]["task"]), (1, &json!(mine)));
        assert_eq!(room["tasks_of_other_coordinators"], json!({"plan": 1}));
        assert!(!asked.to_string().contains("Theirs"));

        let taken = json!({"task": first, "hold": [theirs]});
        let taken = w.call("c1", "run_task_first", taken).unwrap_err();
        assert_eq!(taken, "unknown_task", "not another coordinator's");
        let chosen = json!({"task": first, "hold": [mine]});
        let done = w.call("c1", "run_task_first", chosen).unwrap();
        assert_eq!(done["needs_choice"], Value::Null);
        assert_eq!(done["room"]["full"], json!([]), "{done}");
        assert!(w.stored(&mine).on_hold());
        // With room it asks nothing.
        let next = w
            .call("c1", "run_task_first", json!({"task": first}))
            .unwrap();
        assert_eq!(next["needs_choice"], Value::Null);
        let lacks = w.call("c1", "list_queue", json!({})).unwrap()["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == *first)
            .unwrap()["first"]
            .clone();
        assert_eq!(lacks["place"], 1);
    });
}

// A dead worker (#2904).

/// `d1` as the exit watch saw it.
pub(super) fn d1_looks(away: bool) -> Projects {
    let mut looks = DaemonLooks::default();
    let set = if away {
        &mut looks.away
    } else {
        &mut looks.online
    };
    set.insert("d1".to_owned());
    Projects {
        daemons: Some(looks),
        ..Projects::default()
    }
}

/// How many items of `phase` hold a place.
fn taken(w: &World, phase: &str) -> usize {
    let tasks = w.queue.list(None).unwrap();
    tasks
        .iter()
        .filter(|t| t.phase_text() == phase && slot(t) == Slot::Taken)
        .count()
}

#[test]
fn a_dead_worker_frees_its_place_after_fifteen_minutes_for_each_cause() {
    for cause in BlockCause::DEAD {
        each(|mut w| {
            w.queue.set_kanban(limits(1, 2, 6, 10));
            let (first, second) = (w.add("a", "one", None), w.add("a", "two", None));
            let unit = w.start(&first);
            let mut seen = Projects::default();
            let ends = |state| w.units.set_state(&UnitId::new(&unit), state).unwrap();
            match cause {
                BlockCause::WorkerFailed => ends(UnitState::Failed),
                BlockCause::WorkerStopped => ends(UnitState::Stopped),
                BlockCause::WorkspaceLost => seen.lost = Some([unit.clone()].into()),
                _ => seen = d1_looks(true),
            }
            let before = format!("{:?}", w.units.units().unwrap());
            let (selection, running) = (["a".to_owned()], ["c1".to_owned()]);
            claim(&w.env(), "c1", &selection, &second, false).unwrap_err();
            advance(&w.env(), &seen).unwrap();
            assert_eq!(w.blocks(&first), [cause.as_str()]);
            w.now = 1_899;
            advance(&w.env(), &seen).unwrap();
            emit_capacity_free(&w.env(), &running, true).unwrap();
            assert_eq!(slot(&w.stored(&first)), Slot::Taken, "{cause:?}");
            assert!(w.events("capacity_free").is_empty());
            // The mark alone opens no place; the release opens one, also for who was told before.
            assert_eq!(w.queue.capacity_version().unwrap(), 0, "{cause:?}");
            w.now = 1_900;
            advance(&w.env(), &seen).unwrap();
            assert_eq!(slot(&w.stored(&first)), Slot::Released, "{cause:?}");
            assert_eq!(w.queue.capacity_version().unwrap(), 1, "{cause:?}");
            emit_capacity_free(&w.env(), &running, true).unwrap();
            emit_capacity_free(&w.env(), &running, true).unwrap();
            assert_eq!(w.events("capacity_free").len(), 1, "{cause:?}");
            // The worker and its work stay as they are.
            assert_eq!(format!("{:?}", w.units.units().unwrap()), before);
            assert_eq!(
                (w.phase(&first), w.blocks(&first).len()),
                ("plan".into(), 1)
            );
            claim(&w.env(), "c1", &selection, &second, false).unwrap();
            let told = usize::from(cause != BlockCause::Unreachable);
            assert_eq!(w.events("item_blocked").len(), told, "{cause:?}");
        });
    }
}

#[test]
fn the_waiting_item_enters_when_a_dead_worker_frees_its_place_after_a_restart_too() {
    each(|w| {
        w.queue.set_kanban(limits(2, 1, 6, 10));
        let (first, second) = (w.add("a", "one", None), w.add("a", "two", None));
        let unit = w.planned(&first);
        w.planned(&second);
        w.units
            .set_state(&UnitId::new(&unit), UnitState::Stopped)
            .unwrap();
        w.advance();
        assert_eq!(w.phase(&second), "plan");
        let mut again = on(&w.db, w.units.clone());
        again.now = 1_900;
        again.advance();
        assert_eq!(slot(&again.stored(&first)), Slot::Released);
        assert_eq!(again.phase(&second), "implement");
        let told = again.events("phase_open");
        let session = format!("s-{second}");
        assert_eq!(told.last().unwrap().0.as_deref(), Some(session.as_str()));
    });
}

#[test]
fn a_worker_is_parked_only_while_its_item_needs_no_session() {
    each(|w| {
        let task = w.add("a", "one", None);
        w.planned(&task);
        let units = w.units.units().unwrap();
        // Parking writes the row of the unit, which the units in memory do not have.
        let rows = SqlUnitStore::new(w.db.clone(), TenantId::default());
        let row = NewUnit::new("a", "one", "d1").unwrap();
        let unit = rows.start_unit(row).unwrap().record.id;
        let parked = || rows.units().unwrap().iter().any(StoredUnit::is_parked);
        // The look that asks for it is older than the return of the item.
        assert!(!w.queue.park(&units, &task, &unit, w.now).unwrap());
        assert!(!parked());
        w.call("c1", "hold_task", json!({"task": task})).unwrap();
        assert!(w.queue.park(&units, &task, &unit, w.now).unwrap());
        assert!(parked());
    });
}

#[test]
fn a_shared_daemon_that_is_away_marks_its_item_and_the_time_goes_on_when_its_worker_ends() {
    each(|mut w| {
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        advance(&w.env(), &d1_looks(false)).unwrap();
        assert!(w.blocks(&task).is_empty());
        advance(&w.env(), &d1_looks(true)).unwrap();
        assert_eq!(w.blocks(&task), ["unreachable"]);
        assert!(w.events("item_blocked").is_empty());
        // Nothing is known of the daemon: the mark stays.
        w.advance();
        assert_eq!(w.blocks(&task), ["unreachable"]);
        w.now = 1_500;
        w.units
            .set_state(&UnitId::new(&unit), UnitState::Stopped)
            .unwrap();
        advance(&w.env(), &d1_looks(true)).unwrap();
        assert_eq!(w.blocks(&task), ["worker_stopped"]);
        assert_eq!(w.stored(&task).dead_since, Some(1_000));
        w.now = 1_900;
        advance(&w.env(), &d1_looks(true)).unwrap();
        assert_eq!(slot(&w.stored(&task)), Slot::Released);
    });
}

#[test]
fn a_parked_worker_that_is_not_needed_is_not_marked_when_its_daemon_is_away() {
    each(|w| {
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        w.report(&task, 12);
        let mut units = w.units.units().unwrap();
        units
            .iter_mut()
            .find(|u| u.record.id.as_str() == unit)
            .unwrap()
            .parking
            .at = Some(900);
        let seen = d1_looks(true);
        let reads = Reads {
            units: &units,
            selections: &seen.selections,
            registry: None,
            removed: None,
            lost: None,
            back: None,
            daemons: seen.daemons.as_ref(),
            fresh: false,
            now: w.now,
        };
        w.queue.advance(reads).unwrap();
        assert!(w.blocks(&task).is_empty(), "{:?}", w.blocks(&task));
    });
}

#[test]
fn a_released_item_that_is_resumed_after_a_hold_runs_unless_its_machine_or_workspace_is_gone() {
    for cause in BlockCause::DEAD {
        each(|mut w| {
            let task = w.add("a", "one", None);
            let unit = w.planned(&task);
            let id = UnitId::new(&unit);
            let mut seen = Projects::default();
            match cause {
                BlockCause::WorkerFailed => w.units.set_state(&id, UnitState::Failed).unwrap(),
                BlockCause::WorkerStopped => w.units.set_state(&id, UnitState::Stopped).unwrap(),
                BlockCause::WorkspaceLost => seen.lost = Some([unit.clone()].into()),
                _ => seen = d1_looks(true),
            }
            advance(&w.env(), &seen).unwrap();
            w.now = 1_900;
            advance(&w.env(), &seen).unwrap();
            assert_eq!(slot(&w.stored(&task)), Slot::Released);
            w.call("c1", "hold_task", json!({"task": task})).unwrap();
            w.now = 2_000;
            w.call("c1", "resume_task", json!({"task": task})).unwrap();
            let t = w.stored(&task);
            let waits = Slot::AfterHold { since: 2_000 };
            if matches!(cause, BlockCause::WorkerFailed | BlockCause::WorkerStopped) {
                assert_eq!((slot(&t), t.dead_since), (waits, None), "{cause:?}");
                assert!(w.blocks(&task).is_empty());
                // Its machine is looked at in the tick alone.
                w.saw(1, 0, 0);
                w.advance_revived(true);
                let t = w.stored(&task);
                assert_eq!((slot(&t), t.dead_since), (Slot::Taken, None), "{cause:?}");
                assert!(w.blocks(&task).is_empty());
            } else {
                assert_eq!((slot(&t), t.dead_since), (waits, Some(1_000)), "{cause:?}");
                assert_eq!(w.blocks(&task), [cause.as_str()]);
            }
        });
    }
}

/// The pod that was given back returns once its task asks for it (#2968), so only a mark makes its
/// worker dead: a released task waits for its place again.
#[test]
fn a_worker_whose_pod_was_given_back_is_dead_only_while_a_mark_says_so() {
    each(|mut w| {
        w.projects.ensure("a", "d1", "/a").unwrap();
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        let id = UnitId::new(&unit);
        w.pod_at(&unit, Some(&task), WorkerState::Running, PodAt::Away);
        w.units.set_state(&id, UnitState::Failed).unwrap();
        w.advance();
        w.now = 1_900;
        w.advance();
        let t = w.stored(&task);
        assert_eq!((slot(&t), t.dead_since), (Slot::Released, Some(1_000)));
        w.units.set_state(&id, UnitState::Running).unwrap();
        w.now = 1_950;
        w.advance();
        let t = w.stored(&task);
        assert_eq!(t.dead_since, None);
        assert_ne!(slot(&t), Slot::Released);
        assert!(w.blocks(&task).is_empty());
    });
}

#[test]
fn a_return_at_the_moment_of_the_timeout_puts_no_phase_over_its_limit() {
    each(|mut w| {
        w.queue.set_kanban(limits(5, 2, 6, 10));
        let dead: Vec<String> = ["one", "two"]
            .map(|title| w.add("a", title, None))
            .into_iter()
            .collect();
        let units: Vec<UnitId> = dead.iter().map(|t| UnitId::new(w.planned(t))).collect();
        let waiting = ["three", "four", "five"].map(|title| w.add("a", title, None));
        for task in &waiting {
            w.planned(task);
        }
        for unit in &units {
            w.units.set_state(unit, UnitState::Stopped).unwrap();
        }
        w.advance();
        w.now = 1_900;
        let back = |unit: &UnitId| Projects {
            back: Some([unit.as_str().to_owned()].into()),
            ..Projects::default()
        };
        w.units.set_state(&units[0], UnitState::Running).unwrap();
        advance(&w.env(), &back(&units[0])).unwrap();
        let first = w.stored(&dead[0]);
        assert_eq!((slot(&first), first.dead_since), (Slot::Taken, None));
        assert_eq!(slot(&w.stored(&dead[1])), Slot::Released);
        assert_eq!(taken(&w, "implement"), 2);
        w.units.set_state(&units[1], UnitState::Running).unwrap();
        advance(&w.env(), &back(&units[1])).unwrap();
        let second = w.stored(&dead[1]);
        assert_eq!(slot(&second), Slot::AfterHold { since: 1_900 });
        assert_eq!(second.dead_since, None);
        assert_eq!(taken(&w, "implement"), 2);
    });
}

#[test]
fn a_released_item_is_shown_as_one_without_a_place() {
    each(|mut w| {
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        let shown = |w: &World| {
            let units = w.units.units().unwrap();
            let board = w.queue.board(&units).unwrap();
            let row = task_row(board.task(&task).unwrap(), &board, &Default::default());
            let row = serde_json::to_value(row).unwrap();
            let listed = w.call("c1", "list_queue", json!({})).unwrap();
            let phase = listed["boards"][0]["phases"]["implement"].clone();
            (
                row["holds_slot"].clone(),
                row.get("slot_released").cloned(),
                w.row(&task)["slot_released"].clone(),
                (phase["n"].clone(), phase["released"].clone()),
            )
        };
        let holds = (json!(true), None, json!(false), (json!(1), json!(0)));
        assert_eq!(shown(&w), holds);
        w.units
            .set_state(&UnitId::new(&unit), UnitState::Stopped)
            .unwrap();
        w.advance();
        w.now = 1_900;
        w.advance();
        let released = (
            json!(false),
            Some(json!(true)),
            json!(true),
            (json!(0), json!(1)),
        );
        assert_eq!(shown(&w), released);
    });
}
