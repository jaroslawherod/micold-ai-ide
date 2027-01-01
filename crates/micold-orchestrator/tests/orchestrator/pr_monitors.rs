//! PR monitors in the store and the service (#2778 M6, T071): migration 0025 on both dialects, one
//! monitor per PR, `pr_watched_elsewhere`, the version that keys the events, the events of a read
//! (one copy per linked worker, the coordinator's once, `asker gone` for an ended session), the end
//! rules, readiness by the latest PR per repository, and one batched read per token.

use std::sync::{Arc, Mutex};

use micold_core::coordination::message::{MessageKind, MessageStore};
use micold_core::coordination::pr_monitor::{Ci, CiReason, PrRead, PrRecord, PrState, Review};
use micold_core::coordination::unit::{CoordinatorId, NewUnit, StoredUnit, UnitState};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::{MemoryUnitStore, UnitStore};
use micold_core::platform::process::RunOutcome;
use micold_core::trackers::github::GhRunner;
use micold_orchestrator::coordination::messages::Caller;
use micold_orchestrator::coordination::messages_store::SqlMessageStore;
use micold_orchestrator::coordination::operations::judge_report::Judgement;
use micold_orchestrator::coordination::pr_monitors_store::{Registered, SqlPrStore};
use micold_orchestrator::coordination::pr_watch::{
    apply_read, end_done, link_done, mark_children, poll_once, pr_row, readiness, serve, PrEnv,
    ProjectRepos, Source,
};

use micold_orchestrator::coordination::outbox::Outbox;
use micold_orchestrator::coordination::queue::QueueEnv;
use micold_orchestrator::coordination::queue_store::SqlQueueStore;

use super::store_support::dialect_handles;

fn monitor(r: Registered) -> micold_orchestrator::coordination::pr_monitors_store::Monitor {
    match r {
        Registered::Monitor(m) => *m,
        Registered::Elsewhere => panic!("registered elsewhere"),
    }
}

#[test]
fn migration_0025_and_one_monitor_per_pr_on_each_dialect() {
    for (dialect, handle, _keep) in dialect_handles() {
        let columns = super::store_support::tables_and_columns(&handle, dialect == "postgres");
        for (table, column) in [
            ("pr_monitors", "version"),
            ("pr_monitors", "ci_reason"),
            ("pr_monitors", "ended_at"),
            ("pr_monitor_units", "linked_seq"),
            ("pr_monitors", "base"),
            ("pr_monitors", "checks_unfinished"),
            ("queue_tasks", "trouble"),
        ] {
            assert!(
                columns.iter().any(|(t, c)| t == table && c == column),
                "{dialect}: {table}.{column}"
            );
        }
        let s = SqlPrStore::new(handle.clone(), TenantId::default());
        let a = monitor(s.register("c1", "p", "api", 12, Some("u1"), 10).unwrap());
        let b = monitor(s.register("c1", "p", "api", 12, Some("u2"), 11).unwrap());
        assert_eq!(a.id, b.id, "{dialect}: one monitor for two units");
        assert_eq!(s.links().unwrap().len(), 2, "{dialect}");
        monitor(s.register("c1", "p", "api", 12, Some("u1"), 12).unwrap());
        assert_eq!(
            s.links().unwrap().len(),
            2,
            "{dialect}: a second report changes nothing"
        );
        assert_eq!(
            s.register("c2", "p", "api", 12, None, 13).unwrap(),
            Registered::Elsewhere,
            "{dialect}"
        );
        // Saved only from the version it was read at; a bump keys the next events.
        let mut record = PrRecord::new();
        record.ci = Ci::Failing;
        assert!(s.save(&a.id, 1, &record, true, 20, None).unwrap());
        assert!(
            !s.save(&a.id, 1, &record, true, 21, None).unwrap(),
            "{dialect}: stale save"
        );
        let got = s.get(&a.id).unwrap().unwrap();
        assert_eq!((got.version, got.record.ci), (2, Ci::Failing), "{dialect}");
        let mut failed = got.record.clone();
        failed.failed_head = Some("h1".into());
        assert!(s.save(&a.id, 2, &failed, false, 22, None).unwrap());
        assert_eq!(
            s.get(&a.id).unwrap().unwrap().record.failed_head.as_deref(),
            Some("h1"),
            "{dialect}: the failed head is kept"
        );
        // The base branch (#3072): nothing before a read that names it.
        assert_eq!(a.record.details.base, None, "{dialect}");
        failed.details.base = Some("release/2".into());
        assert!(s.save(&a.id, 2, &failed, false, 23, None).unwrap());
        let based = s.get(&a.id).unwrap().unwrap().record.details.base;
        assert_eq!(based.as_deref(), Some("release/2"), "{dialect}");
        // A check that still runs beside the failed one (#3072).
        assert!(!a.record.details.checks_unfinished, "{dialect}");
        failed.details.checks_unfinished = true;
        assert!(s.save(&a.id, 2, &failed, false, 24, None).unwrap());
        let read = s.get(&a.id).unwrap().unwrap().record;
        assert_eq!(read.details, failed.details, "{dialect}");
        // An ended monitor frees the key: a reopened PR is a new registration.
        assert!(s.end(&a.id, 30).unwrap());
        let c = monitor(s.register("c2", "p", "api", 12, None, 31).unwrap());
        assert_ne!(c.id, a.id, "{dialect}");
        assert_eq!(c.record.details, failed.details, "{dialect}: seeded");
        s.remove_coordinator("c1").unwrap();
        assert_eq!(s.list(None).unwrap().len(), 1, "{dialect}");
    }
}

/// #2900 FR-002, FR-012 (data-model.md, *Stored*): what a lookup finds is linked with the mark, and a
/// report takes the mark away and becomes the latest link; nothing else changes a link.
#[test]
fn a_found_pull_request_is_linked_with_a_mark_that_only_a_report_takes_away() {
    for (dialect, handle, _keep) in dialect_handles() {
        let s = SqlPrStore::new(handle.clone(), TenantId::default());
        let links = |number: u64| -> Vec<(bool, i64)> {
            let of = s.list(None).unwrap();
            let id = &of.iter().find(|m| m.number == number).unwrap().id;
            let all = s.links().unwrap().into_iter();
            all.filter(|l| l.monitor == *id)
                .map(|l| (l.only_monitored, l.seq))
                .collect()
        };
        let found = |number: u64| s.monitor_only("c1", "p", "api", number, "u1", 10).unwrap();
        let report = |number: u64| {
            s.register("c1", "p", "api", number, Some("u1"), 11)
                .unwrap()
        };
        // Found, found again, reported, reported again, found again.
        monitor(found(12));
        assert_eq!(links(12), [(true, 1)], "{dialect}");
        monitor(found(12));
        assert_eq!(links(12), [(true, 1)], "{dialect}: found again");
        monitor(report(13));
        assert_eq!(links(13), [(false, 2)], "{dialect}: a report links as ever");
        monitor(report(12));
        assert_eq!(links(12), [(false, 3)], "{dialect}: reported, the latest");
        monitor(report(12));
        monitor(found(12));
        monitor(found(13));
        assert_eq!(links(12), [(false, 3)], "{dialect}: a report stays one");
        assert_eq!(links(13), [(false, 2)], "{dialect}");
        // A watch without a unit gets the marked link.
        monitor(s.register("c1", "p", "api", 14, None, 12).unwrap());
        assert_eq!(links(14), [], "{dialect}");
        monitor(found(14));
        assert_eq!(links(14), [(true, 4)], "{dialect}");
        s.register("c2", "p", "api", 40, None, 13).unwrap();
        assert_eq!(found(40), Registered::Elsewhere, "{dialect}");
        assert_eq!(links(40), [], "{dialect}: another coordinator's");
    }
}

/// #2900 FR-002, FR-003: a pull request that is only monitored is read and shown, and is not counted
/// for `ready_to_close`.
#[test]
fn a_marked_link_is_shown_and_not_counted_for_ready_to_close() {
    let w = world();
    let u = worker(&w, "b1");
    let unit = u.record.id.as_str();
    monitor(w.prs.monitor_only("c1", "p", "p", 12, unit, 10).unwrap());
    let (monitors, links) = (w.prs.list(None).unwrap(), w.prs.links().unwrap());
    let units = w.units.units().unwrap();
    assert!(readiness(&monitors, &links, &units, &Default::default()).is_empty());
    let named = serde_json::json!({"project": "p", "repository": "p", "number": 12});
    let shown = call(&w, &coordinator(), "get_pr", named).unwrap();
    assert_eq!(shown["units"][0]["unit"], "p / b1");
    assert_eq!(shown["units"][0]["ready_to_close"], false);
    let listed = call(&w, &coordinator(), "list_prs", serde_json::json!({})).unwrap();
    assert_eq!(listed["prs"][0]["units"][0]["unit"], "p / b1");
    assert_eq!(pr_row(&monitors[0], &links).units, [unit]);
    let all = w.messages.list("c1").unwrap();
    let mut rows = vec![micold_orchestrator::coordination::messages::child_row(
        &all, &units[0], None,
    )];
    mark_children(&mut rows, &monitors, &links, &units, &Default::default());
    assert_eq!(rows[0].prs[0].number, 12);
    assert!(!rows[0].ready_to_close);
}

struct World {
    prs: SqlPrStore,
    queue: SqlQueueStore,
    outbox: Outbox,
    messages: SqlMessageStore,
    units: MemoryUnitStore,
    _dir: tempfile::TempDir,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let handle =
        micold_orchestrator::platform::store::StoreHandle::open_sqlite(dir.path()).unwrap();
    World {
        prs: SqlPrStore::new(handle.clone(), TenantId::default()),
        queue: SqlQueueStore::new(handle.clone(), TenantId::default()),
        outbox: Outbox::default(),
        messages: SqlMessageStore::new(handle, TenantId::default()),
        units: MemoryUnitStore::default(),
        _dir: dir,
    }
}

fn env(w: &World) -> PrEnv<'_> {
    PrEnv {
        prs: &w.prs,
        messages: &w.messages,
        units: &w.units,
        now: 100,
        facts: &micold_orchestrator::coordination::operations::judge_report::NoFacts,
    }
}

fn queue(w: &World) -> QueueEnv<'_> {
    QueueEnv {
        queue: &w.queue,
        messages: &w.messages,
        units: &w.units,
        outbox: &w.outbox,
        now: 100,
        yields_to: None,
    }
}

fn worker(w: &World, branch: &str) -> StoredUnit {
    w.units
        .start_unit(
            NewUnit::new("p", branch, "d1")
                .unwrap()
                .for_coordinator(CoordinatorId::new("c1"))
                .with_session(format!("s-{branch}")),
        )
        .unwrap()
}

fn project_of(named: &str) -> Option<ProjectRepos> {
    (named == "p").then(|| ProjectRepos {
        identity: "p".into(),
        name: "p".into(),
        labels: vec!["p".into(), "web".into()],
    })
}

fn call(
    w: &World,
    caller: &Caller,
    tool: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    serve(
        &env(w),
        &queue(w),
        caller,
        &["p".to_owned()],
        &project_of,
        tool,
        &args.to_string(),
    )
    .map(|(v, _)| v)
    .map_err(|e| e.code)
}

fn as_worker(unit: &StoredUnit) -> Caller {
    Caller::Worker {
        unit: Box::new(unit.clone()),
        session: unit.session_id.clone().unwrap(),
    }
}

fn coordinator() -> Caller {
    Caller::Coordinator {
        id: "c1".into(),
        session: "cs".into(),
    }
}

/// (request id, reader, asker gone) of every event.
fn events(w: &World) -> Vec<(String, Option<String>, bool)> {
    w.messages
        .list("c1")
        .unwrap()
        .into_iter()
        .filter(|(m, _)| m.message.kind == MessageKind::Event)
        .map(|(m, s)| {
            (
                m.message.request_id,
                m.message.to_session,
                s.asker_gone_at.is_some(),
            )
        })
        .collect()
}

fn failing(head: &str) -> PrRead {
    PrRead::Read {
        state: PrState::Open,
        ci: Ci::Failing,
        failing_checks: vec!["build".into()],
        review: Review::None,
        head: Some(head.into()),
        branch: None,
        url: Some("https://github.com/o/p/pull/12".into()),
        details: Default::default(),
    }
}

#[test]
fn the_tools_refuse_by_role_and_repository() {
    let w = world();
    let u = worker(&w, "b1");
    let me = as_worker(&u);
    assert_eq!(
        call(&w, &me, "report_pr", serde_json::json!({"number": 0})),
        Err("invalid_pr".into())
    );
    assert_eq!(
        call(
            &w,
            &me,
            "report_pr",
            serde_json::json!({"number": 1, "repository": "web"})
        ),
        Err("not_in_unit".into())
    );
    assert_eq!(
        call(
            &w,
            &me,
            "report_pr",
            serde_json::json!({"number": 1, "repository": "nope"})
        ),
        Err("unknown_repository".into())
    );
    assert_eq!(
        call(&w, &me, "list_prs", serde_json::json!({})),
        Err("worker_pr".into())
    );
    assert_eq!(
        call(
            &w,
            &coordinator(),
            "report_pr",
            serde_json::json!({"number": 1})
        ),
        Err("coordinator_report_pr".into())
    );
    assert_eq!(
        call(
            &w,
            &coordinator(),
            "watch_pr",
            serde_json::json!({"project": "q", "number": 1})
        ),
        Err("project_not_assigned".into())
    );
    assert_eq!(
        call(
            &w,
            &coordinator(),
            "watch_pr",
            serde_json::json!({"project": "p", "number": 1})
        ),
        Err("invalid_argument".into()),
        "repository required"
    );
    let r = call(&w, &me, "report_pr", serde_json::json!({"number": 12})).unwrap();
    assert_eq!(
        (r["state"].as_str(), r["repository"].as_str()),
        (Some("open"), Some("p"))
    );
    assert_eq!(
        call(
            &w,
            &coordinator(),
            "get_pr",
            serde_json::json!({"project": "p", "repository": "p", "number": 13})
        ),
        Err("unknown_pr".into())
    );
    let listed = call(&w, &coordinator(), "list_prs", serde_json::json!({})).unwrap();
    // The unit by the ref the coordinator's other tools take (`close_unit`), not the store's id.
    assert_eq!(listed["prs"][0]["units"][0]["unit"], "p / b1");
    // Another coordinator's PR: refused for report_pr; a done carrying it links nothing.
    w.prs.register("c2", "p", "p", 40, None, 1).unwrap();
    assert_eq!(
        call(&w, &me, "report_pr", serde_json::json!({"number": 40})),
        Err("pr_watched_elsewhere".into())
    );
    let pr = micold_core::coordination::message::PrRef {
        project: "p".into(),
        repository: "p".into(),
        number: 40,
    };
    assert_eq!(
        link_done(&env(&w), &u, &[pr], &Judgement::default())[0]["pr_link"],
        "not_linked"
    );
}

#[test]
fn a_failure_reaches_each_linked_worker_once_and_the_coordinator_once() {
    let w = world();
    let (a, b) = (worker(&w, "b1"), worker(&w, "b2"));
    call(
        &w,
        &as_worker(&a),
        "report_pr",
        serde_json::json!({"number": 12}),
    )
    .unwrap();
    call(
        &w,
        &as_worker(&b),
        "report_pr",
        serde_json::json!({"number": 12}),
    )
    .unwrap();
    let m = w.prs.open().unwrap().remove(0);
    apply_read(&env(&w), &m, &failing("h1")).unwrap();
    assert_eq!(events(&w).len(), 3, "a copy each and the coordinator's");
    // The same failing state read again sends nothing.
    let m = w.prs.open().unwrap().remove(0);
    apply_read(&env(&w), &m, &failing("h1")).unwrap();
    assert_eq!(events(&w).len(), 3);
    // A new head failing again: one new message each; an ended worker's copy is `asker gone`.
    w.units.set_state(&b.record.id, UnitState::Stopped).unwrap();
    let m = w.prs.open().unwrap().remove(0);
    apply_read(&env(&w), &m, &failing("h2")).unwrap();
    let all = events(&w);
    assert_eq!(all.len(), 6);
    let gone: Vec<_> = all.iter().filter(|(_, _, gone)| *gone).collect();
    assert_eq!(gone.len(), 1);
    assert_eq!(gone[0].1.as_deref(), Some("s-b2"));
    assert!(all
        .iter()
        .any(|(k, to, _)| to.is_none() && k == "ci_failed:p/p#12:v3:coordinator"));
}

#[test]
fn merge_ends_the_monitor_and_readiness_counts_the_latest_pr_per_repository() {
    let w = world();
    let u = worker(&w, "b1");
    call(
        &w,
        &as_worker(&u),
        "report_pr",
        serde_json::json!({"number": 1}),
    )
    .unwrap();
    let first = w.prs.open().unwrap().remove(0);
    apply_read(
        &env(&w),
        &first,
        &PrRead::Read {
            state: PrState::Closed,
            ci: Ci::Passing,
            failing_checks: vec![],
            review: Review::None,
            head: None,
            branch: None,
            url: None,
            details: Default::default(),
        },
    )
    .unwrap();
    assert!(w.prs.open().unwrap().is_empty(), "closed ends it");
    let ready = |w: &World| {
        readiness(
            &w.prs.list(None).unwrap(),
            &w.prs.links().unwrap(),
            &w.units.units().unwrap(),
            &Default::default(),
        )
        .get(u.record.id.as_str())
        .copied()
    };
    assert_eq!(ready(&w), Some(false), "a closed PR nothing replaced");
    call(
        &w,
        &as_worker(&u),
        "report_pr",
        serde_json::json!({"number": 2}),
    )
    .unwrap();
    let second = w.prs.open().unwrap().remove(0);
    apply_read(
        &env(&w),
        &second,
        &PrRead::Read {
            state: PrState::Merged,
            ci: Ci::Passing,
            failing_checks: vec![],
            review: Review::Approved,
            head: None,
            branch: None,
            url: None,
            details: Default::default(),
        },
    )
    .unwrap();
    assert_eq!(ready(&w), Some(true), "the replacing PR merged");
    let types: Vec<String> = events(&w).into_iter().map(|(k, _, _)| k).collect();
    assert!(
        types.iter().any(|k| k.starts_with("pr_closed:"))
            && types.iter().any(|k| k.starts_with("pr_merged:"))
    );
    w.units.set_state(&u.record.id, UnitState::Done).unwrap();
    assert_eq!(ready(&w), Some(false), "a done unit is not ready to close");
}

#[test]
fn a_merge_whose_save_was_lost_is_read_again() {
    let w = world();
    let u = worker(&w, "b1");
    call(
        &w,
        &as_worker(&u),
        "report_pr",
        serde_json::json!({"number": 1}),
    )
    .unwrap();
    let stale = w.prs.open().unwrap().remove(0);
    // Another reader saves first, so the version the merge was read at is gone.
    apply_read(&env(&w), &stale, &failing("h1")).unwrap();
    let merged = PrRead::Read {
        state: PrState::Merged,
        ci: Ci::Passing,
        failing_checks: vec![],
        review: Review::None,
        head: Some("h2".to_owned()),
        branch: None,
        url: None,
        details: Default::default(),
    };
    apply_read(&env(&w), &stale, &merged).unwrap();
    let open = w.prs.open().unwrap();
    assert_eq!(open.len(), 1, "the merge was not stored: it is read again");
    assert_eq!(open[0].record.state, PrState::Open);
    apply_read(&env(&w), &open[0], &merged).unwrap();
    assert!(w.prs.open().unwrap().is_empty(), "stored, and so over");
    assert_eq!(w.prs.list(None).unwrap()[0].record.state, PrState::Merged);
}

#[test]
fn a_pr_registered_again_after_its_monitor_ended_is_not_reported_merged_twice() {
    let w = world();
    let u = worker(&w, "b1");
    let merged = PrRead::Read {
        state: PrState::Merged,
        ci: Ci::Passing,
        failing_checks: vec![],
        review: Review::Approved,
        head: Some("h1".into()),
        branch: None,
        url: None,
        details: Default::default(),
    };
    call(
        &w,
        &as_worker(&u),
        "report_pr",
        serde_json::json!({"number": 5}),
    )
    .unwrap();
    let first = w.prs.open().unwrap().remove(0);
    apply_read(&env(&w), &first, &merged).unwrap();
    assert!(w.prs.open().unwrap().is_empty(), "merged ends it");
    call(
        &w,
        &coordinator(),
        "watch_pr",
        serde_json::json!({"project": "p", "repository": "p", "number": 5}),
    )
    .unwrap();
    let again = w.prs.open().unwrap().remove(0);
    assert_eq!(
        again.record.state,
        PrState::Merged,
        "seeded from the ended one"
    );
    apply_read(&env(&w), &again, &merged).unwrap();
    let merges = events(&w)
        .into_iter()
        .filter(|(k, _, _)| k.starts_with("pr_merged:") && k.ends_with(":coordinator"))
        .count();
    assert_eq!(merges, 1, "pr_merged once");
}

#[test]
fn the_client_row_and_the_child_carry_the_pr_and_ready_to_close() {
    let w = world();
    let u = worker(&w, "b1");
    call(
        &w,
        &as_worker(&u),
        "report_pr",
        serde_json::json!({"number": 12}),
    )
    .unwrap();
    let m = w.prs.open().unwrap().remove(0);
    let rows = |w: &World| {
        let units = w.units.units().unwrap();
        let all = w.messages.list("c1").unwrap();
        let mut rows = vec![micold_orchestrator::coordination::messages::child_row(
            &all, &units[0], None,
        )];
        mark_children(
            &mut rows,
            &w.prs.list(None).unwrap(),
            &w.prs.links().unwrap(),
            &units,
            &Default::default(),
        );
        rows.remove(0)
    };
    let child = rows(&w);
    assert_eq!((child.prs.len(), child.prs[0].number), (1, 12));
    assert!(!child.ready_to_close, "open is not ready");
    apply_read(
        &env(&w),
        &m,
        &PrRead::Read {
            state: PrState::Merged,
            ci: Ci::Passing,
            failing_checks: vec![],
            review: Review::Approved,
            head: Some("0123456789abcdef".into()),
            branch: None,
            url: Some("https://github.com/octo/one/pull/12".into()),
            details: Default::default(),
        },
    )
    .unwrap();
    assert!(rows(&w).ready_to_close, "merged is ready to close");
    let stored = w.prs.list(None).unwrap().remove(0);
    let row = pr_row(&stored, &w.prs.links().unwrap());
    assert_eq!(row.key, stored.key());
    assert_eq!(row.head.as_deref(), Some("0123456"));
    assert_eq!(
        row.url.as_deref(),
        Some("https://github.com/octo/one/pull/12")
    );
    assert_eq!(row.units, vec![u.record.id.as_str().to_owned()]);
    assert!(row.ended);
    let wire = serde_json::to_string(&row).unwrap();
    assert!(wire.contains(r#""state":"merged""#) && wire.contains(r#""ci":"passing""#));
}

#[test]
fn a_monitor_ends_when_every_linked_unit_is_done_and_a_watch_only_one_never() {
    let w = world();
    let u = worker(&w, "b1");
    call(
        &w,
        &as_worker(&u),
        "report_pr",
        serde_json::json!({"number": 1}),
    )
    .unwrap();
    call(
        &w,
        &coordinator(),
        "watch_pr",
        serde_json::json!({"project": "p", "repository": "web", "number": 9}),
    )
    .unwrap();
    w.units.set_state(&u.record.id, UnitState::Done).unwrap();
    assert!(end_done(&env(&w)).unwrap());
    let open = w.prs.open().unwrap();
    assert_eq!((open.len(), open[0].number), (1, 9));
}

#[derive(Debug)]
struct Fake {
    answer: String,
    calls: Mutex<u32>,
}

impl GhRunner for Fake {
    fn run(&self, _args: Vec<String>, _timeout: std::time::Duration) -> RunOutcome {
        *self.calls.lock().unwrap() += 1;
        RunOutcome::Exited {
            code: 0,
            stdout: format!("HTTP/1.1 200 OK\r\n\r\n{}", self.answer).into_bytes(),
            stderr: String::new(),
        }
    }
}

#[test]
fn one_cycle_reads_every_pr_of_a_token_in_one_request_and_a_missing_token_is_one_notice() {
    let w = world();
    for n in [1, 2] {
        w.prs.register("c1", "p", "p", n, None, 1).unwrap();
    }
    w.prs.register("c1", "q", "q", 3, None, 1).unwrap();
    let fake = Arc::new(Fake {
        answer: r#"{"data":{"pr0":{"pullRequest":{"state":"OPEN","headRefOid":"h","commits":{"nodes":[]}}},
            "pr1":{"pullRequest":{"state":"MERGED","merged":true,"commits":{"nodes":[]}}}}}"#.into(),
        calls: Mutex::new(0),
    });
    let source_of = |m: &micold_orchestrator::coordination::pr_monitors_store::Monitor| Source {
        repo: micold_core::trackers::github::GithubRepo::from_remote_url("https://github.com/o/p"),
        token: (m.project == "p")
            .then(|| micold_core::access::scoped_credential::SecretToken::new("t")),
    };
    let runner = Arc::clone(&fake);
    let runner_of = move |_| -> Box<dyn GhRunner> {
        Box::new(Fake {
            answer: runner.answer.clone(),
            calls: Mutex::new(0),
        })
    };
    let open = w.prs.open().unwrap();
    poll_once(&env(&w), &open, &source_of, &runner_of, None).unwrap();
    let after = w.prs.list(None).unwrap();
    let q = after.iter().find(|m| m.project == "q").unwrap();
    assert_eq!(
        (q.record.ci, q.record.ci_reason),
        (Ci::Unknown, Some(CiReason::NoToken))
    );
    assert!(
        after.iter().any(|m| m.number == 2 && m.ended_at.is_some()),
        "merged ends"
    );
    // The same reason again: no second notice (FR-078).
    let open = w.prs.open().unwrap();
    poll_once(&env(&w), &open, &source_of, &runner_of, None).unwrap();
    let notices = events(&w)
        .into_iter()
        .filter(|(k, _, _)| k.starts_with("pr_unreadable:"))
        .count();
    assert_eq!(notices, 1);
}

/// The fake GitHub's answer for one PR (alias `pr0`), as `micold-e2e`'s fake scripts it.
fn scripted(state: &str, conclusion: &str, head: &str) -> String {
    serde_json::json!({"data": {"pr0": {"pullRequest": {
        "state": state, "merged": state == "MERGED",
        "url": "https://github.com/octo/repo/pull/1012", "headRefOid": head,
        "commits": {"nodes": [{"commit": {"statusCheckRollup": {"contexts": {"nodes": [
            {"__typename": "CheckRun", "name": "build", "status": "COMPLETED",
             "conclusion": conclusion}]}}}}]}}}}})
    .to_string()
}

#[test]
fn the_kind_prs_flow_names_the_unit_by_its_create_worktree_ref_and_a_merge_is_ready_to_close() {
    // kind `coordinator::prs`: a project registered from a daemon's clone (no name stored, the
    // identity `remote:...`), `create_worktree {"project":"repo"}`, `report_pr` from the worker,
    // `watch_pr`/`get_pr` by the identity, the poller reading open, failing, then merged at h3.
    const IDENTITY: &str = "remote:github.com/octo/repo";
    let rows = vec![
        micold_orchestrator::workspaces::projects_store::ProjectRow {
            identity: IDENTITY.into(),
            ..Default::default()
        },
    ];
    let project_of =
        |named: &str| micold_orchestrator::coordination::pr_watch::project_repos(&rows, named);
    let w = world();
    let u = w
        .units
        .start_unit(
            NewUnit::new(IDENTITY, "msg-0-1", "d1")
                .unwrap()
                .for_coordinator(CoordinatorId::new("c1"))
                .with_session("s-worker"),
        )
        .unwrap();
    // The ref `create_worktree` answers for it: the identity's label stands in for no name.
    let unit = "repo / msg-0-1";
    let call = |caller: &Caller, tool: &str, args: serde_json::Value| {
        serve(
            &env(&w),
            &queue(&w),
            caller,
            &[IDENTITY.to_owned()],
            &project_of,
            tool,
            &args.to_string(),
        )
        .map(|(v, _)| v)
        .unwrap_or_else(|e| panic!("{tool}: {}", e.code))
    };
    let number = 1012;
    call(
        &as_worker(&u),
        "report_pr",
        serde_json::json!({"number": number}),
    );
    call(
        &coordinator(),
        "watch_pr",
        serde_json::json!({"project": IDENTITY, "number": number}),
    );
    let listed = call(&coordinator(), "list_prs", serde_json::json!({}));
    assert_eq!(
        listed["prs"].as_array().unwrap().len(),
        1,
        "one monitor: {listed}"
    );

    let answer = Arc::new(Mutex::new(String::new()));
    let source_of = |m: &micold_orchestrator::coordination::pr_monitors_store::Monitor| Source {
        repo: micold_orchestrator::coordination::pr_watch::repository_url_of(
            &m.project,
            &m.repository,
            &rows,
        )
        .as_deref()
        .and_then(micold_core::trackers::github::GithubRepo::from_remote_url),
        token: Some(micold_core::access::scoped_credential::SecretToken::new(
            "fake-good",
        )),
    };
    let current = Arc::clone(&answer);
    let runner_of = move |_| -> Box<dyn GhRunner> {
        Box::new(Fake {
            answer: current.lock().unwrap().clone(),
            calls: Mutex::new(0),
        })
    };
    let get_pr = || {
        call(
            &coordinator(),
            "get_pr",
            serde_json::json!({"project": IDENTITY, "number": number}),
        )
    };
    let cycle = |state: &str, conclusion: &str, head: &str| {
        *answer.lock().unwrap() = scripted(state, conclusion, head);
        let open = w.prs.open().unwrap();
        poll_once(&env(&w), &open, &source_of, &runner_of, None).unwrap();
    };
    cycle("OPEN", "SUCCESS", "h1");
    assert_eq!(get_pr()["ci"], "passing", "{}", get_pr());
    cycle("OPEN", "FAILURE", "h2");
    cycle("OPEN", "FAILURE", "h2");
    let failed = events(&w)
        .into_iter()
        .filter(|(k, _, _)| k.starts_with("ci_failed:"))
        .count();
    assert_eq!(failed, 2, "the worker's and the coordinator's, once");
    cycle("MERGED", "SUCCESS", "h3");

    let got = get_pr();
    assert_eq!(got["state"], "merged", "{got}");
    assert_eq!(
        got["units"],
        serde_json::json!([{"unit": unit, "ready_to_close": true}]),
        "{got}"
    );
    let listed = call(&coordinator(), "list_prs", serde_json::json!({}));
    assert_eq!(listed["prs"][0]["units"][0]["unit"], unit, "{listed}");
    // The client API's child row: ready to close, not done, carrying the PR.
    let units = w.units.units().unwrap();
    let mut children = vec![micold_orchestrator::coordination::messages::child_row(
        &w.messages.list("c1").unwrap(),
        &units[0],
        None,
    )];
    mark_children(
        &mut children,
        &w.prs.list(None).unwrap(),
        &w.prs.links().unwrap(),
        &units,
        &Default::default(),
    );
    assert!(children[0].ready_to_close);
    assert_eq!(children[0].prs[0].number, number);
    let merged = events(&w)
        .into_iter()
        .filter(|(k, _, _)| k.starts_with("pr_merged:"))
        .count();
    assert_eq!(merged, 1);
}
