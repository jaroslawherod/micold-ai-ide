//! A coordinator's task queue in the store (#2778 M5, T060): migration 0024 on both dialects, the
//! conditional claim (a task starts at most once), the version bump per transition, positions and
//! the tenant capacity counter.

use std::sync::Arc;

use micold_core::coordination::board::{Ending, MoveCause};
use micold_core::coordination::queue::{Enqueue, TaskState};
use micold_core::fleet::record::TenantId;
use micold_orchestrator::coordination::queue_store::SqlQueueStore;
use micold_orchestrator::platform::store::StoreHandle;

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
fn a_task_enqueued_after_finished_ones_goes_after_every_queued_one() {
    for (dialect, handle, _keep) in dialect_handles() {
        let s = store(&handle);
        let mut ids = Vec::new();
        for title in ["one", "two", "three"] {
            let t = s
                .enqueue("c1", new(title, None), &sel(), 10)
                .unwrap()
                .unwrap();
            ids.push(t.task.id);
        }
        for id in &ids[..2] {
            let (units, selections) = (Vec::new(), Default::default());
            let reads = micold_orchestrator::coordination::board_store::Reads {
                units: &units,
                selections: &selections,
                registry: None,
                removed: None,
                lost: None,
                back: None,
                daemons: None,
                fresh: false,
                now: 11,
            };
            s.change(reads, |board| {
                board.end(id, Ending::Done, MoveCause::Closed)
            })
            .unwrap();
        }
        let last = s
            .enqueue("c1", new("four", None), &sel(), 13)
            .unwrap()
            .unwrap();
        let third = s.get(&ids[2]).unwrap().unwrap();
        assert!(
            last.task.position > third.task.position,
            "{dialect}: {} after {}",
            last.task.position,
            third.task.position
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
    use micold_core::coordination::message::{MessageKind, MessageStore, StatePatch};
    use micold_core::coordination::queue::{BlockedCause, TaskState};
    use micold_core::coordination::unit::{CoordinatorId, NewUnit, UnitState};
    use micold_core::coordination::wake::CoordinatorEvent;
    use micold_core::fleet::facts::DaemonFacts;
    use micold_core::fleet::record::TenantId;
    use micold_core::fleet::store::{MemoryUnitStore, UnitStore};
    use micold_core::sessions::start_gate::MemoryFigures;
    use micold_orchestrator::coordination::board::{advance, Projects};
    use micold_orchestrator::coordination::messages_store::SqlMessageStore;
    use micold_orchestrator::coordination::queue::{
        boot, emit_capacity_free, judge_offers, serve, settle, task_branch, QueueEnv,
    };
    use micold_orchestrator::coordination::queue_store::SqlQueueStore;

    use micold_orchestrator::coordination::operations::start_task::link_start;
    use micold_orchestrator::coordination::outbox::Outbox;

    use crate::support::claim;

    struct World {
        queue: SqlQueueStore,
        messages: SqlMessageStore,
        units: MemoryUnitStore,
        outbox: Outbox,
        _dir: tempfile::TempDir,
    }

    fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let handle =
            micold_orchestrator::platform::store::StoreHandle::open_sqlite(dir.path()).unwrap();
        World {
            queue: SqlQueueStore::new(handle.clone(), TenantId::default()),
            messages: SqlMessageStore::new(handle, TenantId::default()),
            units: MemoryUnitStore::default(),
            outbox: Outbox::default(),
            _dir: dir,
        }
    }

    fn env(w: &World) -> QueueEnv<'_> {
        QueueEnv {
            queue: &w.queue,
            messages: &w.messages,
            units: &w.units,
            outbox: &w.outbox,
            now: 100,
            yields_to: None,
        }
    }

    fn call(w: &World, tool: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
        let sel = vec!["a".to_owned()];
        serve(
            &env(w),
            "c1",
            &sel,
            &|p| Some(p.to_owned()),
            &|_| vec!["repo".to_owned()],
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
        claim(&env(w), "c1", &sel, task, false).unwrap();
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
        w.queue.mark_capacity_refused("c1", 1).unwrap();
        assert!(
            events(&w, CoordinatorEvent::CapacityFree.as_str()).is_empty(),
            "an enqueue is not a capacity transition"
        );
        assert!(
            emit_capacity_free(&env(&w), &[], true).unwrap().is_empty(),
            "a coordinator not running gets none"
        );
        emit_capacity_free(&env(&w), &running, true).unwrap();
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert_eq!(
            events(&w, CoordinatorEvent::CapacityFree.as_str()),
            ["capacity_free:c1:v0"],
            "not doubled while undelivered"
        );
        let unit = start(&w, &first);
        w.units
            .set_state(
                &micold_core::coordination::unit::UnitId::new(unit),
                UnitState::Done,
            )
            .unwrap();
        settle(&env(&w)).unwrap();
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert_eq!(
            events(&w, CoordinatorEvent::CapacityFree.as_str()).len(),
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
        // As the coordinator's refused `start_task` does.
        w.queue.forget_offers("c1").unwrap();
        w.queue.mark_capacity_refused("c1", 1).unwrap();
        emit_capacity_free(&env(&w), &running, true).unwrap();
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert_eq!(
            events(&w, CoordinatorEvent::CapacityFree.as_str()),
            ["capacity_free:c1:v0", "capacity_free:c1:v1"],
            "the same version is replayed, not stored twice"
        );
    }

    #[test]
    fn only_a_coordinator_refused_for_capacity_is_told_and_also_after_a_restart() {
        let w = world();
        enqueue(&w, "one", None);
        let running = vec!["c1".to_owned()];
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert!(
            events(&w, CoordinatorEvent::CapacityFree.as_str()).is_empty(),
            "never refused for capacity: not woken"
        );
        w.queue.mark_capacity_refused("c1", 1).unwrap();
        // A restart: a new store handle on the same database.
        let handle =
            micold_orchestrator::platform::store::StoreHandle::open_sqlite(w._dir.path()).unwrap();
        let reopened = SqlQueueStore::new(handle, TenantId::default());
        assert_eq!(reopened.capacity_refused().unwrap(), ["c1"]);
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert_eq!(events(&w, CoordinatorEvent::CapacityFree.as_str()).len(), 1);
        assert!(
            w.queue.capacity_refused().unwrap().is_empty(),
            "told once: forgotten"
        );
    }

    #[test]
    fn a_failed_task_blocks_its_dependent_and_blocked_twice_gives_two_events() {
        let w = world();
        let a = enqueue(&w, "a", None);
        let b = enqueue(&w, "b", Some(&a));
        let sel = vec!["a".to_owned()];
        assert_eq!(
            claim(&env(&w), "c1", &sel, &b, false).unwrap_err().code,
            "task_waiting"
        );
        let unit = start(&w, &a);
        assert_eq!(
            claim(&env(&w), "c1", &sel, &a, false).unwrap_err().code,
            "task_running"
        );
        w.units
            .set_state(
                &micold_core::coordination::unit::UnitId::new(unit),
                UnitState::Done,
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
            events(&w, CoordinatorEvent::ItemBlocked.as_str()).len(),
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
    fn an_edge_to_a_task_that_did_not_succeed_blocks_at_once_with_one_event() {
        let w = world();
        let a = enqueue(&w, "a", None);
        call(&w, "cancel_task", serde_json::json!({"task": a})).unwrap();
        let b = enqueue(&w, "b", Some(&a));
        let got = |id: &str| w.queue.get(id).unwrap().unwrap().task;
        assert_eq!(
            (got(&b).state, got(&b).cause),
            (TaskState::Blocked, Some(BlockedCause::Dependency)),
            "enqueued after a cancelled task"
        );
        assert_eq!(events(&w, CoordinatorEvent::ItemBlocked.as_str()).len(), 1);
        let c = enqueue(&w, "c", None);
        call(
            &w,
            "set_task_after",
            serde_json::json!({"task": c, "after": a}),
        )
        .unwrap();
        assert_eq!(
            (got(&c).state, got(&c).cause),
            (TaskState::Blocked, Some(BlockedCause::Dependency)),
            "an edge set to a cancelled task"
        );
        assert_eq!(events(&w, CoordinatorEvent::ItemBlocked.as_str()).len(), 2);
    }

    #[test]
    fn capacity_free_goes_only_to_a_coordinator_whose_project_has_a_host_with_room() {
        use micold_orchestrator::coordination::host_room::{Look, Machine};
        let w = world();
        enqueue(&w, "one", None);
        let theirs = serde_json::json!({"project": "b", "title": "two", "brief": "go"});
        serve(
            &env(&w),
            "c2",
            &["b".to_owned()],
            &|p| Some(p.to_owned()),
            &|_| vec!["repo".to_owned()],
            "enqueue_task",
            &theirs.to_string(),
        )
        .unwrap();
        // Project a is held only by a host with no memory left; b by one with room.
        let host = |available_mib| Machine {
            facts: Some(DaemonFacts {
                memory: Some(MemoryFigures {
                    limit_mib: 8000,
                    available_mib,
                }),
                live_workers: 0,
                live_coordinators: 0,
                worker_cap: Some(3),
                memory_floor_mib: Some(1000),
                load_limit: 4.0,
                load1: None,
                cores: 4,
                git_author: false,
                measured: Default::default(),
                worker: Default::default(),
            }),
            held: 0,
        };
        let look = |a_mib| Look {
            machines: [
                ("h1".to_owned(), host(a_mib)),
                ("h2".to_owned(), host(4000)),
            ]
            .into(),
            takes: [("a", "h1"), ("b", "h2")]
                .map(|(p, h)| (p.to_owned(), [h.to_owned()].into()))
                .into(),
            own_pods: false,
            cluster: None,
        };
        w.queue.saw(look(10));
        for c in ["c1", "c2"] {
            w.queue.mark_capacity_refused(c, 1).unwrap();
        }
        let running = vec!["c1".to_owned(), "c2".to_owned()];
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert!(
            events(&w, CoordinatorEvent::CapacityFree.as_str()).is_empty(),
            "a has no room"
        );
        assert_eq!(w.messages.list("c2").unwrap().len(), 1, "b has room");
        assert_eq!(w.queue.capacity_refused().unwrap(), ["c1"]);
        w.queue.saw(look(4000));
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert_eq!(events(&w, CoordinatorEvent::CapacityFree.as_str()).len(), 1);
    }

    #[test]
    fn a_replayed_capacity_free_keeps_the_coordinator_marked() {
        let w = world();
        enqueue(&w, "one", None);
        let running = vec!["c1".to_owned()];
        w.queue.mark_capacity_refused("c1", 1).unwrap();
        emit_capacity_free(&env(&w), &running, true).unwrap();
        for (m, _) in w.messages.list("c1").unwrap() {
            let patch = StatePatch {
                acked_at: Some(101),
                ..Default::default()
            };
            w.messages.patch(&m.id, &patch).unwrap();
        }
        // Refused again with no transition since, and the queue has changed meanwhile.
        w.queue.mark_capacity_refused("c1", 1).unwrap();
        enqueue(&w, "two", None);
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert_eq!(events(&w, CoordinatorEvent::CapacityFree.as_str()).len(), 1);
        assert_eq!(w.queue.capacity_refused().unwrap(), ["c1"], "not told yet");
        w.queue.bump_capacity().unwrap();
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert_eq!(events(&w, CoordinatorEvent::CapacityFree.as_str()).len(), 2);
    }

    /// Every coordinator message of `capacity_free`, as (request id, withdrawn).
    fn offers(w: &World) -> Vec<(String, bool)> {
        let mut all: Vec<_> = w
            .messages
            .list("c1")
            .unwrap()
            .into_iter()
            .filter(|(m, _)| {
                m.message.event_type.as_deref() == Some(CoordinatorEvent::CapacityFree.as_str())
            })
            .map(|(m, s)| (m.message.request_id, s.withdrawn_at.is_some()))
            .collect();
        all.sort();
        all
    }

    fn acknowledge(w: &World) {
        for (m, _) in w.messages.list("c1").unwrap() {
            let patch = StatePatch {
                acked_at: Some(101),
                ..Default::default()
            };
            w.messages.patch(&m.id, &patch).unwrap();
        }
    }

    /// A world where `c1` was offered its one queued task.
    fn offered() -> (World, Vec<String>) {
        let w = world();
        enqueue(&w, "one", None);
        let running = vec!["c1".to_owned()];
        w.queue.mark_capacity_refused("c1", 1).unwrap();
        emit_capacity_free(&env(&w), &running, true).unwrap();
        (w, running)
    }

    #[test]
    fn an_offer_of_room_that_is_gone_is_withdrawn_and_made_anew_when_room_returns() {
        let (w, running) = offered();
        emit_capacity_free(&env(&w), &running, false).unwrap();
        assert_eq!(offers(&w), [("capacity_free:c1:v0".to_owned(), true)]);
        assert_eq!(w.queue.capacity_refused().unwrap(), ["c1"]);
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert_eq!(
            offers(&w),
            [
                ("capacity_free:c1:v0".to_owned(), true),
                ("capacity_free:c1:v0:w1".to_owned(), false),
            ]
        );
    }

    #[test]
    fn a_daemon_that_may_still_link_withdraws_nothing_until_its_time_is_over() {
        let (w, running) = offered();
        w.queue.waits_for_daemons(Some(env(&w).now));
        emit_capacity_free(&env(&w), &running, false).unwrap();
        assert_eq!(offers(&w), [("capacity_free:c1:v0".to_owned(), false)]);
        w.queue.waits_for_daemons(Some(env(&w).now - 15 * 60));
        emit_capacity_free(&env(&w), &running, false).unwrap();
        assert_eq!(offers(&w), [("capacity_free:c1:v0".to_owned(), true)]);
    }

    #[test]
    fn room_that_goes_and_returns_after_an_acknowledged_offer_is_not_offered_again() {
        let (w, running) = offered();
        acknowledge(&w);
        // It waits again without having been refused, as after a withdrawn offer.
        w.queue.mark_capacity_refused("c1", 1).unwrap();
        w.queue.bump_capacity().unwrap();
        emit_capacity_free(&env(&w), &running, false).unwrap();
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert_eq!(offers(&w).len(), 1);
        enqueue(&w, "two", None);
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert_eq!(offers(&w).len(), 2, "one more task is news");
    }

    #[test]
    fn a_refused_start_that_the_coordinator_did_not_call_keeps_what_it_read() {
        let (w, running) = offered();
        acknowledge(&w);
        // What an auto-start refused for want of room records.
        w.queue.mark_capacity_refused("c1", 1).unwrap();
        w.queue.bump_capacity().unwrap();
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert_eq!(offers(&w).len(), 1);
    }

    #[test]
    fn an_offer_withdrawn_for_a_held_task_is_made_again_on_its_release() {
        let w = world();
        let task = enqueue(&w, "one", None);
        let running = vec!["c1".to_owned()];
        w.queue.mark_capacity_refused("c1", 1).unwrap();
        emit_capacity_free(&env(&w), &running, true).unwrap();
        w.queue.set_held(&task, true).unwrap();
        judge_offers(&env(&w), &running, true).unwrap();
        assert_eq!(offers(&w), [("capacity_free:c1:v0".to_owned(), true)]);
        // No transition of capacity comes with the release.
        w.queue.set_held(&task, false).unwrap();
        judge_offers(&env(&w), &running, true).unwrap();
        judge_offers(&env(&w), &running, true).unwrap();
        assert_eq!(
            offers(&w),
            [
                ("capacity_free:c1:v0".to_owned(), true),
                ("capacity_free:c1:v0:w1".to_owned(), false),
            ]
        );
    }

    #[test]
    fn an_offer_of_cancelled_tasks_is_withdrawn_and_nothing_is_offered() {
        let w = world();
        let task = enqueue(&w, "one", None);
        let running = vec!["c1".to_owned()];
        w.queue.mark_capacity_refused("c1", 1).unwrap();
        emit_capacity_free(&env(&w), &running, true).unwrap();
        call(&w, "cancel_task", serde_json::json!({"task": task})).unwrap();
        judge_offers(&env(&w), &running, true).unwrap();
        assert_eq!(offers(&w), [("capacity_free:c1:v0".to_owned(), true)]);
    }

    #[test]
    fn capacity_free_waits_for_a_free_slot() {
        let w = world();
        enqueue(&w, "one", None);
        let running = vec!["c1".to_owned()];
        w.queue.mark_capacity_refused("c1", 1).unwrap();
        assert!(
            emit_capacity_free(&env(&w), &running, false)
                .unwrap()
                .is_empty(),
            "no daemon has room"
        );
        assert!(events(&w, CoordinatorEvent::CapacityFree.as_str()).is_empty());
        emit_capacity_free(&env(&w), &running, true).unwrap();
        assert_eq!(events(&w, CoordinatorEvent::CapacityFree.as_str()).len(), 1);
    }

    #[test]
    fn a_start_links_the_unit_it_answered_and_a_failed_one_is_queued_again() {
        let w = world();
        let sel = vec!["a".to_owned()];
        let started = enqueue(&w, "one", None);
        let refused = enqueue(&w, "two", None);
        claim(&env(&w), "c1", &sel, &started, false).unwrap();
        claim(&env(&w), "c1", &sel, &refused, false).unwrap();
        // The unit is named by the start's answer: no lookup by project and branch.
        assert_eq!(
            link_start(&env(&w), &started, Ok("u-answered".to_owned())).unwrap(),
            "u-answered"
        );
        let got = |id: &str| w.queue.get(id).unwrap().unwrap();
        assert_eq!(got(&started).unit.as_deref(), Some("u-answered"));
        let err = link_start(
            &env(&w),
            &refused,
            Err(
                micold_core::platform::protocol::messages::CoordinatorCallError::new(
                    "no_capacity",
                    "no daemon has room",
                ),
            ),
        )
        .unwrap_err();
        assert_eq!(err.code, "no_capacity");
        assert_eq!(got(&refused).task.state, TaskState::Queued);
    }

    #[test]
    fn boot_links_or_requeues_a_claimed_task_and_starts_nothing() {
        let w = world();
        let linked = enqueue(&w, "one", None);
        let lost = enqueue(&w, "two", None);
        let sel = vec!["a".to_owned()];
        claim(&env(&w), "c1", &sel, &linked, false).unwrap();
        claim(&env(&w), "c1", &sel, &lost, false).unwrap();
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
        let err = claim(&env(&w), "c1", &["b".to_owned()], &t, false).unwrap_err();
        assert_eq!(err.code, "project_not_assigned");
        assert_eq!(
            w.queue.get(&t).unwrap().unwrap().task.state,
            TaskState::Blocked
        );
        let selected = Projects::of("c1", &["a".to_owned()]);
        advance(&env(&w), &selected).unwrap();
        assert_eq!(
            w.queue.get(&t).unwrap().unwrap().task.state,
            TaskState::Queued
        );
    }
}

/// The user's side over `/api/ws` (#2778 M5, T064): `list_queue` a read, `reorder_queue_task` and
/// `cancel_queue_task` writes a viewer is forbidden; the feed's snapshot carries the tasks.
mod ws {
    use std::time::Duration;

    use micold_core::access::auth::Role;
    use micold_core::coordination::queue::Enqueue;
    use micold_core::fleet::record::TenantId;
    use micold_orchestrator::coordination::queue_store::SqlQueueStore;
    use micold_orchestrator::platform::store::StoreHandle;
    use micold_orchestrator::platform::ws::ApiOptions;
    use serde_json::{json, Value};

    use crate::ws_coordinators::register;
    use crate::ws_support::{authed, Api, Ws};

    const A: &str = "remote:github.com/acme/a";

    async fn start(role: Role) -> Api {
        let options = ApiOptions {
            poll: Duration::from_millis(50),
            ..authed(role)
        };
        Api::start_with_tokens(options, |_, _| {}).await
    }

    /// A coordinator on `A` with tasks `one`, `two` (after `one`) and `three`; its id and the
    /// task ids.
    async fn seeded(api: &Api, ws: &mut Ws) -> (String, Vec<String>) {
        register(ws, &[A]).await;
        let made = ws
            .ask(json!({"id":2,"type":"create_coordinator","name":"api","projects":[A]}))
            .await;
        let id = made["coordinator"]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{made}"))
            .to_owned();
        let data = api.orchestrator.dir.path().to_path_buf();
        let coordinator = id.clone();
        let tasks = tokio::task::spawn_blocking(move || {
            let store = SqlQueueStore::new(
                StoreHandle::open_sqlite(&data).unwrap(),
                TenantId::default(),
            );
            let mut ids: Vec<String> = Vec::new();
            for (title, after) in [("one", None), ("two", Some(0)), ("three", None)] {
                let after = after.map(|at: usize| ids[at].clone());
                let task = Enqueue {
                    project: A,
                    title,
                    brief: "do it",
                    after: after.as_deref(),
                };
                let t = store
                    .enqueue(&coordinator, task, &[A.to_owned()], 5)
                    .unwrap()
                    .unwrap();
                ids.push(t.task.id);
            }
            ids
        })
        .await
        .unwrap();
        (id, tasks)
    }

    fn refused(reply: &Value, reason: &str) {
        assert_eq!(reply["type"], "error", "{reply}");
        assert_eq!(reply["reason"], reason, "{reply}");
    }

    fn titles(listed: &Value) -> Vec<&str> {
        listed["tasks"]
            .as_array()
            .unwrap_or_else(|| panic!("{listed}"))
            .iter()
            .map(|t| t["title"].as_str().unwrap())
            .collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_user_lists_reorders_and_cancels_and_nothing_starts() {
        let api = start(Role::Owner).await;
        let mut ws = api.client().await;
        let (coordinator, ids) = seeded(&api, &mut ws).await;
        let listed = ws
            .ask(json!({"id":3,"type":"list_queue","coordinator":coordinator}))
            .await;
        assert_eq!(listed["type"], "queue", "{listed}");
        assert_eq!(titles(&listed), ["one", "two", "three"]);
        assert_eq!(listed["tasks"][1]["after"], json!(ids[0]), "{listed}");
        assert!(
            listed["tasks"][0].get("brief").is_none(),
            "no brief: {listed}"
        );
        refused(
            &ws.ask(json!({"id":4,"type":"list_queue","coordinator":"nobody"}))
                .await,
            "not_found",
        );
        // A position past the end means last; nothing starts.
        let moved = ws
            .ask(json!({"id":5,"type":"reorder_queue_task","task":ids[0],"position":99}))
            .await;
        assert_eq!(moved["type"], "task", "{moved}");
        assert_eq!(moved["task"]["phase"], "todo", "{moved}");
        let listed = ws
            .ask(json!({"id":6,"type":"list_queue","coordinator":coordinator}))
            .await;
        assert_eq!(titles(&listed), ["two", "three", "one"]);
        // Cancelling `one` blocks `two`, which waits for it.
        let cancelled = ws
            .ask(json!({"id":7,"type":"cancel_queue_task","task":ids[0]}))
            .await;
        assert_eq!(cancelled["task"]["phase"], "cancelled", "{cancelled}");
        refused(
            &ws.ask(json!({"id":8,"type":"cancel_queue_task","task":ids[0]}))
                .await,
            "task_finished",
        );
        refused(
            &ws.ask(json!({"id":9,"type":"reorder_queue_task","task":"none","position":0}))
                .await,
            "not_found",
        );
        let listed = ws
            .ask(json!({"id":10,"type":"list_queue","coordinator":coordinator}))
            .await;
        let two = listed["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["title"] == "two")
            .unwrap();
        assert_eq!(
            (&two["phase"], &two["blocks"][0]["cause"]),
            (&json!("todo"), &json!("dependency"))
        );
        // The feed's snapshot carries the queue.
        let snapshot = ws.ask(json!({"id":11,"type":"subscribe"})).await;
        let fed = snapshot["snapshot"]["tasks"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(fed.len(), 3, "{snapshot}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_viewer_lists_the_queue_and_is_forbidden_to_reorder_or_cancel() {
        let api = start(Role::Viewer).await;
        let mut ws = api.client().await;
        for (id, body) in [
            (
                1,
                json!({"type":"reorder_queue_task","task":"t","position":0}),
            ),
            (2, json!({"type":"cancel_queue_task","task":"t"})),
            (4, json!({"type":"remove_task_dependency","task":"t"})),
        ] {
            let mut body = body;
            body["id"] = json!(id);
            let reply = ws.ask(body).await;
            assert_eq!(reply["code"], "forbidden", "{reply}");
        }
        let listed = ws
            .ask(json!({"id":3,"type":"list_queue","coordinator":"nobody"}))
            .await;
        refused(&listed, "not_found");
    }
}
