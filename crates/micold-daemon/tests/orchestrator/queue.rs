//! A coordinator's task queue in the store (#2778 M5, T060): migration 0024 on both dialects, the
//! conditional claim (a task starts at most once), the version bump per transition, positions and
//! the tenant capacity counter.

use std::sync::Arc;

use micold_core::orchestrator::queue::{BlockedCause, Enqueue, TaskState};
use micold_core::orchestrator::TenantId;
use micold_daemon::orchestrator::db::queue::SqlQueueStore;
use micold_daemon::orchestrator::db::StoreHandle;

use super::store_support::dialect_handles;

fn store(handle: &Arc<StoreHandle>) -> SqlQueueStore {
    SqlQueueStore::new(handle.clone(), TenantId::default())
}

fn sel() -> Vec<String> {
    vec!["a".to_owned()]
}

fn new<'a>(title: &'a str, after: Option<&'a str>) -> Enqueue<'a> {
    Enqueue {
        project: "a",
        title,
        brief: "do the thing",
        after,
    }
}

#[test]
fn migration_0024_creates_the_queue_and_the_capacity_counter_on_each_dialect() {
    for (dialect, handle, _keep) in dialect_handles() {
        let columns = super::store_support::tables_and_columns(&handle, dialect == "postgres");
        for (table, column) in [
            ("queue_tasks", "position"),
            ("queue_tasks", "after_task"),
            ("queue_tasks", "version"),
            ("queue_tasks", "unit_id"),
            ("capacity_versions", "version"),
        ] {
            assert!(
                columns.iter().any(|(t, c)| t == table && c == column),
                "{dialect}: {table}.{column}"
            );
        }
    }
}

#[test]
fn enqueue_appends_in_order_and_refuses_by_the_rules() {
    for (dialect, handle, _keep) in dialect_handles() {
        let s = store(&handle);
        let a = s
            .enqueue("c1", new("one", None), &sel(), 10)
            .unwrap()
            .unwrap();
        let b = s
            .enqueue("c1", new("two", Some(&a.task.id)), &sel(), 11)
            .unwrap()
            .unwrap();
        assert_eq!((a.task.position, b.task.position), (0, 1), "{dialect}");
        assert_eq!(b.task.after.as_deref(), Some(a.task.id.as_str()));
        assert_eq!(a.task.state, TaskState::Queued);
        assert_eq!(a.task.version, 1);
        let other = Enqueue {
            project: "b",
            ..new("x", None)
        };
        assert_eq!(
            s.enqueue("c1", other, &sel(), 12)
                .unwrap()
                .unwrap_err()
                .code(),
            "project_not_assigned"
        );
        assert_eq!(
            s.enqueue("c2", new("x", Some(&a.task.id)), &sel(), 12)
                .unwrap()
                .unwrap_err()
                .code(),
            "unknown_task",
            "{dialect}: an edge to another queue"
        );
        let listed = s.list(Some("c1")).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].brief, "do the thing");
    }
}

#[test]
fn the_claim_wins_once_and_a_failed_start_puts_it_back() {
    for (dialect, handle, _keep) in dialect_handles() {
        let s = store(&handle);
        let t = s
            .enqueue("c1", new("one", None), &sel(), 10)
            .unwrap()
            .unwrap();
        let id = t.task.id.as_str();
        assert!(s.claim(id, 20).unwrap(), "{dialect}");
        assert!(!s.claim(id, 21).unwrap(), "{dialect}: a second claim loses");
        let running = s.get(id).unwrap().unwrap();
        assert_eq!(running.task.state, TaskState::Running);
        assert_eq!((running.task.version, running.started_at), (2, Some(20)));
        assert!(s.unclaim(id).unwrap());
        assert_eq!(s.get(id).unwrap().unwrap().task.state, TaskState::Queued);
        assert!(s.claim(id, 22).unwrap());
        assert!(s.link_unit(id, "u1").unwrap());
        assert!(
            !s.unclaim(id).unwrap(),
            "{dialect}: a linked start is not undone"
        );
        let linked = s.get(id).unwrap().unwrap();
        assert_eq!(
            (linked.unit.as_deref(), linked.task.version),
            (Some("u1"), 4)
        );
    }
}

#[test]
fn a_transition_bumps_the_version_only_from_the_state_it_names() {
    for (dialect, handle, _keep) in dialect_handles() {
        let s = store(&handle);
        let t = s
            .enqueue("c1", new("one", None), &sel(), 10)
            .unwrap()
            .unwrap();
        let id = t.task.id.as_str();
        let blocked = Some(BlockedCause::Dependency);
        assert!(s
            .transition(id, TaskState::Queued, TaskState::Blocked, blocked, 11)
            .unwrap());
        assert!(
            !s.transition(id, TaskState::Queued, TaskState::Cancelled, None, 12)
                .unwrap(),
            "{dialect}"
        );
        let got = s.get(id).unwrap().unwrap().task;
        assert_eq!(
            (got.state, got.cause, got.version),
            (TaskState::Blocked, blocked, 2)
        );
    }
}

#[test]
fn positions_and_the_capacity_counter_persist_across_a_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = {
        let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
        let s = store(&handle);
        let a = s
            .enqueue("c1", new("one", None), &sel(), 10)
            .unwrap()
            .unwrap();
        let b = s
            .enqueue("c1", new("two", None), &sel(), 10)
            .unwrap()
            .unwrap();
        s.set_positions(&[(b.task.id.clone(), 0), (a.task.id.clone(), 1)])
            .unwrap();
        assert_eq!(s.capacity_version().unwrap(), 0);
        assert_eq!(s.bump_capacity().unwrap(), 1);
        assert_eq!(s.bump_capacity().unwrap(), 2);
        (a.task.id, b.task.id)
    };
    let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
    let s = store(&handle);
    let order: Vec<String> = s
        .list(Some("c1"))
        .unwrap()
        .into_iter()
        .map(|t| t.task.id)
        .collect();
    assert_eq!(order, [b, a]);
    assert_eq!(s.capacity_version().unwrap(), 2);
}

mod service {
    use micold_core::orchestrator::message::{MessageKind, MessageStore, StatePatch};
    use micold_core::orchestrator::queue::{TaskState, CAPACITY_FREE_EVENT, TASK_BLOCKED_EVENT};
    use micold_core::orchestrator::{
        CoordinatorId, MemoryUnitStore, NewUnit, TenantId, UnitState, UnitStore,
    };
    use micold_daemon::orchestrator::db::messages::SqlMessageStore;
    use micold_daemon::orchestrator::db::queue::SqlQueueStore;
    use micold_daemon::orchestrator::queue::{
        boot, claim, emit_capacity_free, serve, settle, task_branch, QueueEnv,
    };

    struct World {
        queue: SqlQueueStore,
        messages: SqlMessageStore,
        units: MemoryUnitStore,
        _dir: tempfile::TempDir,
    }

    fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let handle = micold_daemon::orchestrator::db::StoreHandle::open_sqlite(dir.path()).unwrap();
        World {
            queue: SqlQueueStore::new(handle.clone(), TenantId::default()),
            messages: SqlMessageStore::new(handle, TenantId::default()),
            units: MemoryUnitStore::default(),
            _dir: dir,
        }
    }

    fn env(w: &World) -> QueueEnv<'_> {
        QueueEnv {
            queue: &w.queue,
            messages: &w.messages,
            units: &w.units,
            now: 100,
        }
    }

    fn call(w: &World, tool: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
        let sel = vec!["a".to_owned()];
        serve(
            &env(w),
            "c1",
            &sel,
            &|p| Some(p.to_owned()),
            tool,
            &args.to_string(),
        )
        .map(|(v, _)| v)
        .map_err(|e| e.code)
    }

    fn enqueue(w: &World, title: &str, after: Option<&str>) -> String {
        let v = call(
            w,
            "enqueue_task",
            serde_json::json!({"project": "a", "title": title, "brief": "go", "after": after}),
        )
        .unwrap();
        v["id"].as_str().unwrap().to_owned()
    }

    fn events(w: &World, kind: &str) -> Vec<String> {
        w.messages
            .list("c1")
            .unwrap()
            .into_iter()
            .filter(|(m, _)| {
                m.message.kind == MessageKind::Event
                    && m.message.event_type.as_deref() == Some(kind)
            })
            .map(|(m, _)| m.message.request_id)
            .collect()
    }

    fn start(w: &World, task: &str) -> String {
        let sel = vec!["a".to_owned()];
        claim(&env(w), "c1", &sel, task).unwrap();
        let unit = w
            .units
            .start_unit(
                NewUnit::new("a", task_branch(task), "d1")
                    .unwrap()
                    .for_coordinator(CoordinatorId::new("c1"))
                    .with_session(format!("s-{task}")),
            )
            .unwrap();
        w.queue.link_unit(task, unit.record.id.as_str()).unwrap();
        unit.record.id.as_str().to_owned()
    }

    #[test]
    fn capacity_free_is_once_per_transition_and_not_doubled_while_undelivered() {
        let w = world();
        let first = enqueue(&w, "one", None);
        enqueue(&w, "two", None);
        let running = vec!["c1".to_owned()];
        assert!(
            events(&w, CAPACITY_FREE_EVENT).is_empty(),
            "an enqueue is not a capacity transition"
        );
        assert!(
            emit_capacity_free(&env(&w), &[]).unwrap().is_empty(),
            "a coordinator not running gets none"
        );
        emit_capacity_free(&env(&w), &running).unwrap();
        emit_capacity_free(&env(&w), &running).unwrap();
        assert_eq!(
            events(&w, CAPACITY_FREE_EVENT),
            ["capacity_free:c1:v0"],
            "not doubled while undelivered"
        );
        let unit = start(&w, &first);
        w.units
            .set_state(
                &micold_core::orchestrator::UnitId::new(unit),
                UnitState::Done,
            )
            .unwrap();
        settle(&env(&w)).unwrap();
        emit_capacity_free(&env(&w), &running).unwrap();
        assert_eq!(
            events(&w, CAPACITY_FREE_EVENT).len(),
            1,
            "still undelivered: none added"
        );
        for (m, _) in w.messages.list("c1").unwrap() {
            let patch = StatePatch {
                acked_at: Some(101),
                ..Default::default()
            };
            w.messages.patch(&m.id, &patch).unwrap();
        }
        emit_capacity_free(&env(&w), &running).unwrap();
        emit_capacity_free(&env(&w), &running).unwrap();
        assert_eq!(
            events(&w, CAPACITY_FREE_EVENT),
            ["capacity_free:c1:v0", "capacity_free:c1:v1"],
            "the same version is replayed, not stored twice"
        );
    }

    #[test]
    fn a_failed_task_blocks_its_dependent_and_blocked_twice_gives_two_events() {
        let w = world();
        let a = enqueue(&w, "a", None);
        let b = enqueue(&w, "b", Some(&a));
        let sel = vec!["a".to_owned()];
        assert_eq!(
            claim(&env(&w), "c1", &sel, &b).unwrap_err().code,
            "task_waiting"
        );
        let unit = start(&w, &a);
        assert_eq!(
            claim(&env(&w), "c1", &sel, &a).unwrap_err().code,
            "task_running"
        );
        w.units
            .set_state(
                &micold_core::orchestrator::UnitId::new(unit),
                UnitState::Failed,
            )
            .unwrap();
        settle(&env(&w)).unwrap();
        let state = |id: &str| w.queue.get(id).unwrap().unwrap().task.state;
        assert_eq!(
            (state(&a), state(&b)),
            (TaskState::Failed, TaskState::Blocked)
        );
        let c = enqueue(&w, "c", None);
        call(
            &w,
            "set_task_after",
            serde_json::json!({"task": b, "after": c}),
        )
        .unwrap();
        assert_eq!(state(&b), TaskState::Queued, "a changed edge unblocks it");
        call(&w, "cancel_task", serde_json::json!({"task": c})).unwrap();
        assert_eq!(state(&b), TaskState::Blocked);
        assert_eq!(
            events(&w, TASK_BLOCKED_EVENT).len(),
            2,
            "blocked twice, two events"
        );
        assert_eq!(
            call(
                &w,
                "set_task_after",
                serde_json::json!({"task": c, "after": b})
            )
            .unwrap_err(),
            "task_finished"
        );
        assert_eq!(
            call(
                &w,
                "set_task_after",
                serde_json::json!({"task": b, "after": b})
            )
            .unwrap_err(),
            "dependency_cycle"
        );
    }

    #[test]
    fn boot_links_or_requeues_a_claimed_task_and_starts_nothing() {
        let w = world();
        let linked = enqueue(&w, "one", None);
        let lost = enqueue(&w, "two", None);
        let sel = vec!["a".to_owned()];
        claim(&env(&w), "c1", &sel, &linked).unwrap();
        claim(&env(&w), "c1", &sel, &lost).unwrap();
        w.units
            .start_unit(
                NewUnit::new("a", task_branch(&linked), "d1")
                    .unwrap()
                    .for_coordinator(CoordinatorId::new("c1")),
            )
            .unwrap();
        let before = w.units.units().unwrap().len();
        boot(&env(&w)).unwrap();
        let got = |id: &str| w.queue.get(id).unwrap().unwrap();
        assert_eq!(got(&linked).task.state, TaskState::Running);
        assert!(got(&linked).unit.is_some());
        assert_eq!(got(&lost).task.state, TaskState::Queued);
        assert_eq!(
            w.units.units().unwrap().len(),
            before,
            "boot starts nothing"
        );
    }

    #[test]
    fn a_project_outside_the_selection_blocks_the_task_until_it_is_selected_again() {
        let w = world();
        let t = enqueue(&w, "one", None);
        let err = claim(&env(&w), "c1", &["b".to_owned()], &t).unwrap_err();
        assert_eq!(err.code, "project_not_assigned");
        assert_eq!(
            w.queue.get(&t).unwrap().unwrap().task.state,
            TaskState::Blocked
        );
        assert!(
            micold_daemon::orchestrator::queue::reselect(&env(&w), "c1", &["a".to_owned()])
                .unwrap()
        );
        assert_eq!(
            w.queue.get(&t).unwrap().unwrap().task.state,
            TaskState::Queued
        );
    }
}
