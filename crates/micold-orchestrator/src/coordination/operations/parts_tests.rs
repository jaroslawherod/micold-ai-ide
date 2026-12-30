//! A task with several pull requests in a row (#2814 FR-039), over its stores alone: what happens
//! between the merge of one part and the report of the next.

use micold_core::coordination::board::{DecisionKind, PrResult};
use micold_core::coordination::kanban::KanbanDefaults;
use micold_core::coordination::message::{Outcome, PrRef};
use micold_core::coordination::pr_monitor::{CheckLink, Ci, PrDetails, PrRead, PrState, Review};
use micold_core::fleet::facts::DaemonFacts;
use micold_core::fleet::store::UnitStore as _;
use serde_json::{json, Value};

use super::fixtures::{askers, repos, Board};
use super::judge_report::Judgement;
use super::{hold_task, record_plan, report_done, report_pr, resume_task};
use crate::coordination::board::{advance, reported, tell_resumed, wall_ms, Projects};
use crate::coordination::board_store::{Loaded, Reads};
use crate::coordination::decisions_store::NewDecision;
use crate::coordination::host_room::{Look, Machine};
use crate::coordination::pr_monitors_store::Registered;
use crate::coordination::pr_watch::{apply_read, link_done};
use crate::coordination::queue::{task_row, QueueEnv};
use crate::coordination::queue_store::StoredTask;

/// The last look: `d1` has room for the workers.
fn saw_room(board: &Board) {
    let machine = Machine {
        facts: Some(DaemonFacts {
            memory: None,
            live_workers: 0,
            live_coordinators: 0,
            worker_cap: Some(8),
            memory_floor_mib: None,
            load_limit: 1.0,
            load1: None,
            cores: 1,
            git_author: false,
            measured: Default::default(),
            worker: Default::default(),
        }),
        held: 0,
    };
    board.coordination.queue.saw(Look {
        machines: [("d1".to_owned(), machine)].into(),
        takes: [("p".to_owned(), ["d1".to_owned()].into())].into(),
        ..Look::default()
    });
}

/// A worker of `c1`, past PLAN unless IMPLEMENT had no room.
struct Worker {
    task: String,
    unit: String,
    session: &'static str,
}

fn env_at(board: &Board, now: i64) -> QueueEnv<'_> {
    QueueEnv {
        now,
        ..board.coordination.queue_env()
    }
}

fn start(board: &Board, title: &str, session: &'static str) -> Worker {
    let (task, unit) = board.worker(title, session);
    record_plan::run(&env_at(board, 1_000), &unit, "do it").unwrap();
    Worker {
        task,
        unit,
        session,
    }
}

fn implement_limit(board: &Board, limit: u32) {
    let mut defaults = KanbanDefaults::default();
    defaults.limits.implement = limit;
    defaults.limits.return_overflow = 0;
    board.coordination.queue.set_kanban(defaults);
}

fn look(board: &Board, now: i64) {
    advance(&env_at(board, now), &Projects::default()).unwrap();
}

fn stored(board: &Board, w: &Worker) -> StoredTask {
    board.coordination.queue.get(&w.task).unwrap().unwrap()
}

fn phase(board: &Board, w: &Worker) -> String {
    stored(board, w).phase_text().to_owned()
}

/// `report_pr` by `w`, as it is served.
fn report(board: &Board, w: &Worker, number: u64, more: Option<bool>) -> Result<(), String> {
    let env = env_at(board, 1_000);
    let prs = board.coordination.pr_env(1_000);
    let unit = board.unit(w.session);
    report_pr::run(&prs, &env, &unit, &repos, Some("p"), number, more).map_err(|e| e.code)?;
    let before = wall_ms();
    while wall_ms() == before {
        std::thread::yield_now();
    }
    reported(&env, &w.unit, wall_ms()).map_err(|e| e.code)?;
    Ok(())
}

/// What GitHub says of pull request `number`, and a look at the board.
fn read(board: &Board, number: u64, state: PrState, ci: Ci) {
    let prs = board.coordination.pr_env(1_000);
    let all = prs.prs.list(None).unwrap();
    let monitor = all.into_iter().find(|m| m.number == number).unwrap();
    let failing = ci == Ci::Failing;
    let checks: Vec<CheckLink> = failing
        .then(|| CheckLink {
            name: "build".to_owned(),
            url: None,
        })
        .into_iter()
        .collect();
    let read = PrRead::Read {
        state,
        ci,
        failing_checks: checks.iter().map(|c| c.name.clone()).collect(),
        review: Review::None,
        head: Some("h1".to_owned()),
        branch: None,
        url: None,
        details: Box::new(PrDetails {
            checks,
            merge_state: "clean".to_owned(),
            ..PrDetails::default()
        }),
    };
    apply_read(&prs, &monitor, &read).unwrap();
    look(board, 1_000);
}

fn done(board: &Board, w: &Worker, numbers: &[u64]) -> Vec<PrRef> {
    let prs: Vec<PrRef> = numbers
        .iter()
        .map(|&number| PrRef {
            project: "p".to_owned(),
            repository: "p".to_owned(),
            number,
        })
        .collect();
    let report = report_done::Report {
        request_id: "d1".to_owned(),
        outcome: Outcome::Succeeded,
        body: "",
        prs: prs.clone(),
    };
    let env = env_at(board, wall_ms() / 1000);
    report_done::run(&env, &board.unit(w.session), w.session, report).unwrap();
    prs
}

/// The bodies of the messages that tell a worker of a part that merged.
fn told_of_a_part(board: &Board) -> Vec<Value> {
    let all = env_at(board, 1_000).messages.list("c1").unwrap();
    all.into_iter()
        .filter_map(|(m, _)| serde_json::from_str::<Value>(&m.message.body).ok())
        .filter(|body| body["cause"] == "part_merged")
        .collect()
}

fn change<R>(board: &Board, now: i64, f: impl FnOnce(&mut Loaded) -> R) -> R {
    let projects = Projects::default();
    let units = board.coordination.units.units().unwrap();
    let reads = Reads {
        units: &units,
        selections: &projects.selections,
        registry: None,
        removed: None,
        lost: None,
        back: None,
        daemons: None,
        fresh: false,
        now,
    };
    board.coordination.queue.change(reads, f).unwrap().0
}

/// The first part of `w`, reported with more to follow, merges.
fn first_part_merges(board: &Board, w: &Worker) {
    report(board, w, 7, Some(true)).unwrap();
    assert_eq!(phase(board, w), "ci");
    read(board, 7, PrState::Merged, Ci::Passing);
}

/// The first part merges while another task holds the only place of IMPLEMENT.
fn merged_while_implement_is_full(board: &Board) -> Worker {
    implement_limit(board, 1);
    let first = start(board, "one", "s1");
    report(board, &first, 7, Some(true)).unwrap();
    let other = start(board, "two", "s2");
    assert_eq!(phase(board, &other), "implement");
    read(board, 7, PrState::Merged, Ci::Passing);
    assert_eq!(phase(board, &first), "ci", "it waits for its place");
    first
}

#[test]
fn a_done_that_names_the_next_pull_request_first_waits_for_its_links() {
    let board = Board::new();
    let w = start(&board, "one", "s1");
    first_part_merges(&board, &w);
    assert_eq!(phase(&board, &w), "implement");

    let named = done(&board, &w, &[8]);
    look(&board, 1_000);
    assert_eq!(phase(&board, &w), "implement", "#8 is not linked yet");
    link_done(
        &board.coordination.pr_env(1_000),
        &board.unit("s1"),
        &named,
        &Judgement::default(),
    );
    look(&board, 1_000);
    assert_ne!(phase(&board, &w), "done", "#8 is open");
}

#[test]
fn a_part_that_merged_before_its_task_was_held_is_told_once() {
    let board = Board::new();
    let w = merged_while_implement_is_full(&board);
    let by = &askers()[0];
    hold_task::run(&env_at(&board, 2_000), by, &w.task).unwrap();
    implement_limit(&board, 2);
    saw_room(&board);
    resume_task::run(&env_at(&board, 3_000), by, &w.task).unwrap();
    look(&board, 3_000);
    assert_eq!(phase(&board, &w), "implement");

    let env = env_at(&board, 3_000);
    let loaded = board
        .coordination
        .queue
        .board(&board.coordination.units.units().unwrap())
        .unwrap();
    let task = loaded.task(&w.task).unwrap();
    tell_resumed(&env, &loaded, task, w.session).unwrap();
    look(&board, 3_000);
    let told = told_of_a_part(&board);
    assert_eq!(told.len(), 1, "{told:?}");
}

#[test]
fn a_worker_that_reported_the_next_pull_request_is_not_told_to_open_it() {
    let board = Board::new();
    let w = merged_while_implement_is_full(&board);
    report(&board, &w, 8, None).unwrap();
    read(&board, 8, PrState::Open, Ci::Failing);
    implement_limit(&board, 2);
    look(&board, 1_000);
    assert_eq!(phase(&board, &w), "implement");
    let told = told_of_a_part(&board);
    assert_eq!(told, Vec::<Value>::new());
}

#[test]
fn the_first_report_of_a_worker_counts_after_another_linked_the_pull_request() {
    let board = Board::new();
    let w = start(&board, "one", "s1");
    report(&board, &w, 7, Some(true)).unwrap();
    let named = [PrRef {
        project: "p".to_owned(),
        repository: "p".to_owned(),
        number: 8,
    }];
    link_done(
        &board.coordination.pr_env(1_000),
        &board.unit("s1"),
        &named,
        &Judgement::default(),
    );
    report(&board, &w, 8, None).unwrap();
    assert!(!stored(&board, &w).follow.more);
}

#[test]
fn a_refused_report_says_nothing() {
    let board = Board::new();
    let w = start(&board, "one", "s1");
    let db = &board.coordination.reservations_db;
    let made = "INSERT INTO coordinators (tenant_id, id, name) VALUES ('default', 'c2', 'two')";
    db.run(sqlx::query(made).execute(db.pool())).unwrap();
    let prs = board.coordination.pr_env(1_000);
    let registered = prs.prs.register("c2", "p", "p", 7, None, 1_000).unwrap();
    assert!(matches!(registered, Registered::Monitor(_)));

    let refused = report(&board, &w, 7, Some(true)).unwrap_err();
    assert_eq!(refused, "pr_watched_elsewhere");
    assert_eq!(stored(&board, &w).follow, Default::default());
}

#[test]
fn the_next_part_is_not_shown_as_approved_by_the_last_ones_user() {
    let board = Board::new();
    let w = start(&board, "one", "s1");
    report(&board, &w, 7, Some(true)).unwrap();
    read(&board, 7, PrState::Open, Ci::Passing);
    assert_eq!(phase(&board, &w), "review_ship");
    let approval = NewDecision {
        id: "x1".to_owned(),
        kind: DecisionKind::Approve,
        by: Some(("u1".to_owned(), "Ann".to_owned())),
        note: None,
        heads: vec![("p".to_owned(), 7, "h1".to_owned())],
    };
    change(&board, 1_000, |b| b.decide(&w.task, approval, 1_000)).unwrap();
    change(&board, 1_000, |b| {
        b.edit_decision(&w.task, |d| {
            d.decision.heads[0].result = Some(PrResult::Merged);
        });
    });
    read(&board, 7, PrState::Merged, Ci::Passing);
    assert_eq!(phase(&board, &w), "implement");

    let loaded = board.coordination.queue.board(&[]).unwrap();
    let task = loaded.task(&w.task).unwrap();
    let row = task_row(task, &loaded, &Default::default());
    assert_eq!(json!(row.decision), Value::Null);
}
