//! A task's own approval and the links between tasks (#3247, FR-006, FR-036 to FR-040, US2): the
//! user's setter, the void marks that outlive what made them, and the merge gate.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::coordination::pr_monitor::{Ci, PrState};
use micold_core::coordination::settings::approval::{ApprovalChange, ApprovalPreview, Waiver};
use micold_core::coordination::settings::{Approval, InForce, Source};
use micold_core::platform::client_api::messages::ApprovalConfirmation;
use micold_orchestrator::coordination::board_store::Reads;
use micold_orchestrator::coordination::operations::{cancel_task, Asker};
use micold_orchestrator::coordination::service::CoordinationService;
use micold_orchestrator::coordination::settings_store::Of;
use micold_orchestrator::platform::runtime::Services;
use serde_json::json;

use super::gate::{after_claim, auto_merged};
use super::{coordinators, exec, rejected, settings};
use crate::board::{each, on, World};
use crate::merge_gate::Hub;
use crate::support::TestClock;

use Approval::{NotRequired, Required};

struct Rig {
    service: Arc<CoordinationService>,
    _dir: tempfile::TempDir,
}

fn rig(w: &World) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let services = Services::open(w.db.clone(), dir.path(), TestClock::new(1_000)).unwrap();
    Rig {
        service: services.coordination.clone(),
        _dir: dir,
    }
}

impl Rig {
    /// Sets `value` at `task`, confirming what it reaches when asked to.
    fn choose(&self, task: &str, value: Option<Approval>) {
        let set = |confirm: Option<&ApprovalConfirmation>| {
            let made = self.service.set_task_setting("ann", task, value, confirm);
            made.unwrap().err()
        };
        if let Some(shown) = set(None) {
            assert_eq!(set(Some(&confirmation(&shown))), None);
        }
    }
}

fn confirmation(shown: &ApprovalPreview) -> ApprovalConfirmation {
    ApprovalConfirmation {
        projects: shown.projects.clone(),
        tasks: shown.tasks.clone(),
    }
}

/// A task of `coordinator` in project "a" for issue `issue`.
fn task(w: &World, coordinator: &str, issue: u64) -> String {
    let title = format!("issue {issue}");
    let args = json!({"project": "a", "title": title, "brief": "go", "issue": {"number": issue}});
    let made = w.call(coordinator, "enqueue_task", args).unwrap();
    made["id"].as_str().unwrap().to_owned()
}

/// Links the pull request `pr` to each of `tasks`, as their workers' reports would.
fn link(w: &World, tasks: &[&str], pr: &str) {
    for task in tasks {
        let insert =
            sqlx::query("INSERT INTO task_prs (tenant_id, task, pr) VALUES ('default', $1, $2)")
                .bind(*task)
                .bind(pr);
        w.db.block_on(async { insert.execute(w.db.pool()).await.map(drop) })
            .unwrap()
            .unwrap();
    }
}

fn approval(w: &World, task: &str) -> InForce<Approval> {
    let board = w.queue.board(&[]).unwrap();
    board.approval_of(board.task(task).unwrap())
}

fn linked_to(id: &str, issue: u64) -> InForce<Approval> {
    InForce {
        value: Required,
        source: Source::LinkedTask {
            id: id.to_owned(),
            title: format!("issue {issue}"),
        },
    }
}

fn of_task(value: Approval) -> InForce<Approval> {
    InForce {
        value,
        source: Source::Task,
    }
}

fn rows(w: &World, task: &str) -> BTreeMap<String, String> {
    let rows = settings(&w.db).rows(Of::Task(task)).unwrap();
    rows.into_iter().collect()
}

/// The stored "not required" of `task`.
fn waiver(w: &World, task: &str) -> Option<Waiver> {
    let row = rows(w, task).remove("approval_waived")?;
    Some(serde_json::from_str(&row).unwrap())
}

fn void_by(w: &World, task: &str) -> Option<String> {
    waiver(w, task).and_then(|waiver| waiver.void_by)
}

/// The details of the audit entries of the tasks' settings, by task.
fn audited(w: &World) -> Vec<Vec<String>> {
    let entry = |row: Vec<String>| (row[1] == "task.setting_set").then_some(row);
    let rows = w.audited().into_iter().zip(w.audit_details());
    rows.filter_map(|(row, detail)| {
        let row = entry(row)?;
        Some(vec![row[0].clone(), row[2].clone(), detail[0].clone()])
    })
    .collect()
}

fn entry(task: &str, detail: &str) -> Vec<String> {
    vec!["ann".to_owned(), task.to_owned(), detail.to_owned()]
}

/// R4, US2 4: the link of a report made before the upgrade holds after a rejection and a second
/// report.
#[test]
fn a_second_report_after_the_upgrade_keeps_the_first_link() {
    each(|w| {
        coordinators(&w, &["c1"]);
        w.require(false);
        let rig = rig(&w);
        let other = task(&w, "c1", 8);
        rig.choose(&other, Some(Required));
        let one = task(&w, "c1", 9);
        let unit = w.planned(&one);
        let monitor = w.report(&one, 12);
        // What the worker reported before the upgrade is only in the task's own row.
        exec(
            &w.db,
            "UPDATE queue_tasks SET follow = '{\"reported\":[\"repo#9\"]}' WHERE phase <> 'todo'",
        );
        link(&w, &[&other], "repo#9");
        assert_eq!(approval(&w, &one), linked_to(&other, 8));

        w.read_at(&monitor, "h1", "", PrState::Open, Ci::Passing);
        rejected(&w, &one, &unit);
        assert_eq!(approval(&w, &one), linked_to(&other, 8));
        w.planned(&one);
        w.report(&one, 13);
        assert_eq!(approval(&w, &one), linked_to(&other, 8));
    });
}

/// FR-039: an ended task and the tasks of a removed coordinator keep their links.
#[test]
fn links_hold_after_a_task_ended_and_its_coordinator_was_removed() {
    each(|w| {
        coordinators(&w, &["c1", "c2"]);
        w.require(false);
        let rig = rig(&w);
        let (one, other) = (task(&w, "c1", 8), task(&w, "c2", 9));
        rig.choose(&other, Some(Required));
        link(&w, &[&one, &other], "repo#5");
        assert_eq!(approval(&w, &one), linked_to(&other, 9));

        let reads = Reads {
            units: &[],
            selections: &BTreeMap::new(),
            registry: None,
            removed: Some("c2"),
            lost: None,
            back: None,
            daemons: None,
            fresh: false,
            now: w.now,
        };
        w.queue.change(reads, |_| ()).unwrap();
        cancel_task::run(&w.env(), Asker::Coordinator("c2"), &other).ok();
        assert!(!w.queue.get(&other).unwrap().unwrap().is_open());
        assert_eq!(approval(&w, &one), linked_to(&other, 9));
        assert_eq!(approval(&w, &other), of_task(Required));
    });
}

/// R5: a waiver that became void while no item moved stays void once the other task needs the
/// approval no more, after a restart too.
#[test]
fn a_void_waiver_stays_void_after_the_other_tasks_requirement_is_lifted() {
    each(|w| {
        coordinators(&w, &["c1", "c2"]);
        w.require(false);
        let rig = rig(&w);
        let set = |value, confirm: Option<&ApprovalConfirmation>| {
            let made = rig
                .service
                .set_coordinator_setting("ann", "c2", value, confirm);
            made.unwrap().err()
        };
        assert_eq!(set(Some(Required), None), None);
        let (one, other) = (task(&w, "c1", 8), task(&w, "c2", 9));
        rig.choose(&one, Some(NotRequired));
        assert_eq!(approval(&w, &one), of_task(NotRequired));
        link(&w, &[&one, &other], "repo#5");

        let restarted = on(&w.db, w.units.clone());
        assert_eq!(approval(&restarted, &one), linked_to(&other, 9));
        assert_eq!(void_by(&restarted, &one), None);
        let shown = set(None, None).expect("needs the confirmation");
        assert_eq!(set(None, Some(&confirmation(&shown))), None);

        assert_eq!(void_by(&restarted, &one), Some(other.clone()));
        assert_eq!(approval(&restarted, &one), linked_to(&other, 9));
        assert_eq!(approval(&restarted, &other).value, NotRequired);
    });
}

#[test]
fn a_void_waiver_stays_void_after_the_project_needs_the_approval_no_more() {
    each(|w| {
        coordinators(&w, &["c1"]);
        w.require(true);
        let rig = rig(&w);
        let (one, other) = (task(&w, "c1", 8), task(&w, "c1", 9));
        rig.choose(&one, Some(NotRequired));
        assert_eq!(approval(&w, &one), of_task(NotRequired));
        link(&w, &[&one, &other], "repo#5");

        w.require(false);

        assert_eq!(void_by(&w, &one), Some(other.clone()));
        assert_eq!(approval(&w, &one), linked_to(&other, 9));
        assert_eq!(approval(&w, &other).value, NotRequired);
    });
}

#[test]
fn a_board_run_that_moves_nothing_stores_the_void_mark() {
    each(|w| {
        coordinators(&w, &["c1"]);
        w.require(true);
        let rig = rig(&w);
        let (one, other) = (task(&w, "c1", 8), task(&w, "c1", 9));
        rig.choose(&one, Some(NotRequired));
        link(&w, &[&one, &other], "repo#5");
        w.advance();
        assert_eq!(void_by(&w, &one), Some(other.clone()));
    });
}

/// US2 1, 2 and 5: what the setter stores and records.
#[test]
fn a_choice_at_a_task_is_stored_and_audited_once() {
    each(|w| {
        coordinators(&w, &["c1"]);
        w.require(true);
        let rig = rig(&w);
        let one = task(&w, "c1", 8);
        let shown = rig
            .service
            .set_task_setting("ann", &one, Some(NotRequired), None);
        let shown = shown.unwrap().unwrap_err();
        assert!(!shown.lift, "{shown:?}");
        assert_eq!(rows(&w, &one), BTreeMap::new());

        let confirm = confirmation(&shown);
        let made = rig
            .service
            .set_task_setting("ann", &one, Some(NotRequired), Some(&confirm));
        assert_eq!(made.unwrap().unwrap().0.id, one);
        assert_eq!(waiver(&w, &one), Some(Waiver::default()));
        rig.choose(&one, Some(NotRequired));
        rig.choose(&one, Some(Required));
        assert_eq!(approval(&w, &one), of_task(Required));
        assert_eq!(
            rows(&w, &one).keys().collect::<Vec<_>>(),
            ["approval_required"]
        );
        assert_eq!(
            audited(&w),
            [
                entry(&one, "setting=approval before=none after=not_required"),
                entry(&one, "setting=approval before=not_required after=required"),
            ]
        );
    });
}

/// US2 4: a lift reaches the linked tasks, and its confirmation names them.
#[test]
fn a_lift_is_confirmed_with_the_tasks_it_reaches() {
    each(|w| {
        coordinators(&w, &["c1"]);
        w.require(false);
        let rig = rig(&w);
        let (one, other) = (task(&w, "c1", 8), task(&w, "c1", 8));
        rig.choose(&other, Some(Required));
        assert_eq!(approval(&w, &one).value, Required);

        let lift = |confirm: Option<&ApprovalConfirmation>| {
            let made = rig.service.set_task_setting("ann", &one, None, confirm);
            made.unwrap().err()
        };
        let shown = lift(None).expect("needs the confirmation");
        assert!(shown.lift, "{shown:?}");
        let wanted: BTreeSet<_> = [one.clone(), other.clone()].into();
        assert_eq!(shown.tasks.iter().cloned().collect::<BTreeSet<_>>(), wanted);
        let mut short = confirmation(&shown);
        short.tasks.pop();
        assert_eq!(lift(Some(&short)), Some(shown.clone()));
        assert_eq!(approval(&w, &one).value, Required);

        assert_eq!(lift(Some(&confirmation(&shown))), None);
        assert_eq!(approval(&w, &one).value, NotRequired);
        assert_eq!(rows(&w, &other), BTreeMap::new());
        let detail = format!("setting=approval before=required after=none lifted={other}");
        assert_eq!(audited(&w)[1..], [entry(&one, &detail)]);
    });
}

#[test]
fn an_ended_or_unknown_task_takes_no_choice() {
    each(|w| {
        coordinators(&w, &["c1"]);
        w.require(true);
        let rig = rig(&w);
        let one = task(&w, "c1", 8);
        cancel_task::run(&w.env(), Asker::Coordinator("c1"), &one).unwrap();
        for id in [one.as_str(), "no-such-task"] {
            let refused = rig
                .service
                .set_task_setting("ann", id, Some(Required), None);
            let fix = micold_core::coordination::board::AutoFix::Off;
            let as_auto_fix = rig.service.set_task_auto_fix("ann", id, fix);
            assert_eq!(refused.unwrap_err().code, as_auto_fix.unwrap_err().code);
            let change = ApprovalChange::Task {
                task: id.to_owned(),
                value: Some(Required),
            };
            assert!(rig.service.preview_approval(&change).is_err(), "{id}");
        }
        assert_eq!(rows(&w, &one), BTreeMap::new());
        assert_eq!(audited(&w), Vec::<Vec<String>>::new());
    });
}

/// US2 1: the merge gate reads the task's own value, and its audit says so.
#[test]
fn a_waiting_green_task_set_to_not_required_merges_after_the_confirmation() {
    each(|w| {
        coordinators(&w, &["c1"]);
        w.require(true);
        let rig = rig(&w);
        let (one, _) = w.in_review();
        let hub = Hub::with(&[("repo", 12)]);
        assert_eq!(w.gate(&hub), [""; 0]);
        assert_eq!(w.phase(&one), "review_ship");

        rig.choose(&one, Some(NotRequired));

        assert_eq!(w.gate(&hub), [auto_merged(12, "task")]);
        assert_eq!(hub.merges(), 1);
        assert_eq!(w.phase(&one), "handoff");
    });
}

#[test]
fn required_set_at_a_task_between_claim_and_send_stops_the_merge() {
    each(|w| {
        coordinators(&w, &["c1"]);
        w.require(false);
        let rig = rig(&w);
        let (one, _) = w.in_review();
        let hub = Hub::with(&[("repo", 12)]);
        let told = after_claim(&w, &hub, &one, &|| rig.choose(&one, Some(Required)));
        assert_eq!(told, [""; 0]);
        assert_eq!(w.gate(&hub), [""; 0]);
        assert_eq!(hub.merges(), 0);
        assert_eq!(w.phase(&one), "review_ship");
    });
}

/// The board's budget with many tasks: most of them ended, each with a pull request of its own.
#[test]
fn ten_thousand_tasks_load_within_the_boards_budget() {
    use sqlx::{Column as _, Row as _};
    each(|w| {
        coordinators(&w, &["c1"]);
        w.require(true);
        let one = task(&w, "c1", 8);
        cancel_task::run(&w.env(), Asker::Coordinator("c1"), &one).unwrap();
        link(&w, &[&one], "repo#1");
        w.db.block_on(async {
            let row = sqlx::query("SELECT * FROM queue_tasks")
                .fetch_one(w.db.pool())
                .await?;
            let columns: Vec<&str> = row.columns().iter().map(|c| c.name()).collect();
            let values: Vec<String> = columns
                .iter()
                .map(|c| match *c {
                    "id" => "id || '-' || CAST(n.i AS TEXT)".to_owned(),
                    other => other.to_owned(),
                })
                .collect();
            let numbers = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n \
                           WHERE i < 10000)";
            let (columns, values) = (columns.join(", "), values.join(", "));
            sqlx::query(&format!(
                "{numbers} INSERT INTO queue_tasks ({columns}) \
                 SELECT {values} FROM queue_tasks CROSS JOIN n"
            ))
            .execute(w.db.pool())
            .await?;
            sqlx::query(
                "INSERT INTO task_prs (tenant_id, task, pr) SELECT tenant_id, id, 'own#' || id \
                 FROM queue_tasks",
            )
            .execute(w.db.pool())
            .await
            .map(drop)
        })
        .unwrap()
        .unwrap();

        let started = Instant::now();
        let board = w.queue.board(&[]).unwrap();
        let took = started.elapsed();
        assert_eq!(board.tasks.len(), 10_001);
        assert!(took < Duration::from_secs(5), "{took:?}");
    });
}
