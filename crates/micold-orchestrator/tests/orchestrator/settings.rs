//! The settings of coordinators and tasks (#3247). Here the store: an upgrade changes no value in
//! force, the values survive a restart, and the links of a task to its pull requests never end.
//! `gate` is the merge gate, `requests` the client requests, `agents` what an agent reads and
//! cannot write, `pace` the four values of a coordinator's pace.

mod agents;
mod gate;
mod overrides;
mod pace;
mod requests;

use std::collections::BTreeSet;
use std::sync::Arc;

use micold_core::coordination::board::{AutoFix, DecisionKind};
use micold_core::coordination::pr_monitor::{Ci, PrState};
use micold_core::coordination::settings::{resolve, Approval, InForce, Source};
use micold_core::coordination::unit::{UnitId, UnitState};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore;
use micold_orchestrator::coordination::queue_store::SqlQueueStore;
use micold_orchestrator::coordination::settings_store::{Of, SqlSettingsStore};
use micold_orchestrator::platform::store::StoreHandle;

use super::board::{each, World};
use super::store_migrations::seeded_at;

const TOOL: &str = "remote:github.com/acme-org/tool";

fn settings(db: &Arc<StoreHandle>) -> SqlSettingsStore {
    SqlSettingsStore::new(Arc::clone(db), TenantId::default())
}

fn queue(db: &Arc<StoreHandle>) -> SqlQueueStore {
    SqlQueueStore::new(Arc::clone(db), TenantId::default())
}

/// SC-002, US4 1 and 3: nothing has a new value, the project's approval holds with the project as
/// its source, and what #3072 turned off stays off.
#[test]
fn a_store_from_before_the_feature_keeps_its_values() {
    for target in seeded_at("0051") {
        target.execute(
            "UPDATE project_registry SET require_approval = 0 \
             WHERE identity = 'remote:github.com/acme-org/tool'",
        );
        let db = target.open().unwrap();
        let board = queue(&db).board(&[]).unwrap();

        assert_eq!(board.approval_off(), BTreeSet::from([TOOL.to_owned()]));
        for (id, own) in &board.settings {
            assert_eq!(own.approval, None, "{id}");
        }
        let in_force = resolve(
            None,
            board.settings["c1"].approval,
            Some((TOOL, Approval::NotRequired)),
            Approval::Required,
        );
        let identity = TOOL.to_owned();
        assert_eq!(
            in_force,
            InForce {
                value: Approval::NotRequired,
                source: Source::Project { identity },
            }
        );

        assert_eq!(board.settings["c1"].auto_fix, Some(false));
        assert_eq!(board.settings["implicit"].auto_fix, None);
        assert!(!board.tasks.is_empty());
        for task in &board.tasks {
            assert_eq!(task.auto_fix, AutoFix::Off, "{}", task.task.id);
            assert!(!board.auto_fix_of(task).in_force, "{}", task.task.id);
        }
    }
}

/// US4 1: the values are rows of their own, read again after a restart.
#[test]
fn the_values_survive_a_restart() {
    for target in seeded_at("0051") {
        let db = target.open().unwrap();
        let store = settings(&db);
        let (c1, task) = (Of::Coordinator("c1"), Of::Task("t1"));
        store.set(c1, "approval", Some("required")).unwrap();
        store.set(c1, "approval", Some("not_required")).unwrap();
        store.set(task, "max_ci_bounces", Some("5")).unwrap();
        drop((store, db));

        let db = target.open().unwrap();
        let store = settings(&db);
        let row = |setting: &str, value: &str| (setting.to_owned(), value.to_owned());
        assert_eq!(store.rows(c1).unwrap(), [row("approval", "not_required")]);
        assert_eq!(store.rows(task).unwrap(), [row("max_ci_bounces", "5")]);
        let board = queue(&db).board(&[]).unwrap();
        assert_eq!(board.settings["c1"].approval, Some(Approval::NotRequired));
        assert_eq!(board.settings["c1"].auto_fix, Some(false));

        store.set(c1, "approval", None).unwrap();
        assert_eq!(store.rows(c1).unwrap(), []);
    }
}

fn keys(keys: &[&str]) -> BTreeSet<String> {
    keys.iter().map(|k| (*k).to_owned()).collect()
}

/// Rejects `task`, in REVIEW with pull request 12 of the worker `unit`, to TODO.
fn rejected(w: &World, task: &str, unit: &str) {
    w.asks(task, DecisionKind::RejectTodo, "h1").unwrap();
    w.advance();
    w.units
        .set_state(&UnitId::new(unit), UnitState::Done)
        .unwrap();
}

/// R4: a link never ends, whatever the next attempt reports.
#[test]
fn a_reported_pull_request_survives_a_rejection_and_a_second_report() {
    each(|w| {
        let store = settings(&w.db);
        let task = w.add("a", "one", None);
        let unit = w.planned(&task);
        let monitor = w.report(&task, 12);
        assert_eq!(store.pull_requests(&task).unwrap(), keys(&["repo#12"]));
        // What the worker reported before the upgrade is only in the task's own row.
        exec(
            &w.db,
            "UPDATE queue_tasks SET follow = '{\"reported\":[\"repo#9\"]}'",
        );
        w.read_at(&monitor, "h1", "", PrState::Open, Ci::Passing);

        rejected(&w, &task, &unit);
        let after = w.queue.get(&task).unwrap().unwrap();
        assert!(after.follow.reported.is_empty(), "{after:?}");
        assert_eq!(
            store.pull_requests(&task).unwrap(),
            keys(&["repo#12", "repo#9"])
        );

        w.planned(&task);
        w.report(&task, 13);
        assert_eq!(
            store.pull_requests(&task).unwrap(),
            keys(&["repo#12", "repo#13", "repo#9"])
        );
    });
}

/// Stores the records of the coordinators `ids`: the board reads the values of those only.
fn coordinators(w: &World, ids: &[&str]) {
    let tenant = TenantId::default();
    for id in ids {
        let insert =
            sqlx::query("INSERT INTO coordinators (tenant_id, id, name) VALUES ($1, $2, $3)")
                .bind(tenant.as_str())
                .bind(*id)
                .bind(*id);
        w.db.block_on(async { insert.execute(w.db.pool()).await.map(drop) })
            .unwrap()
            .unwrap();
    }
}

fn exec(db: &StoreHandle, sql: &'static str) {
    db.block_on(async { sqlx::query(sql).execute(db.pool()).await.map(drop) })
        .unwrap()
        .unwrap();
}
