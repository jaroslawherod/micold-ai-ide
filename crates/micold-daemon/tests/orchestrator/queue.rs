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
