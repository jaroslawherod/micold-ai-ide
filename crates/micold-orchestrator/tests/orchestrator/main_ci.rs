//! #2905: the watching of CI on the default branch, over the store and a scripted GitHub.

use std::sync::Arc;

use micold_core::coordination::main_ci::{JobResult, RepoState, Run, Workflow};
use micold_core::coordination::message::{MessageKind, MessageStore, NewMessage, RUNTIME_SENDER};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use micold_orchestrator::coordination::main_ci_store::SqlMainCiStore;
use micold_orchestrator::coordination::main_ci_watch::Budget;
use micold_orchestrator::coordination::messages_store::SqlMessageStore;
use micold_orchestrator::platform::store::StoreHandle;

use crate::store_support::dialect_handles;

const REPO: &str = "octo/repo";

fn store(db: &Arc<StoreHandle>) -> SqlMainCiStore {
    SqlMainCiStore::new(Arc::clone(db), TenantId::default())
}

fn messages(db: &Arc<StoreHandle>, coordinator: &str) -> Vec<String> {
    let store = SqlMessageStore::new(Arc::clone(db), TenantId::default());
    let all = store.list(coordinator).unwrap();
    all.into_iter().map(|(m, _)| m.message.request_id).collect()
}

fn sample(branch: &str) -> RepoState {
    let run = Run {
        id: 1,
        attempt: 2,
        workflow: 7,
        number: 4,
        commit: "abc".to_owned(),
        url: "https://github.com/octo/repo/actions/runs/1".to_owned(),
        created_at: "2026-12-28T09:00:00Z".to_owned(),
    };
    let jobs = [("lint".to_owned(), JobResult { run, failed: true })];
    let ci = Workflow {
        name: "CI".to_owned(),
        jobs: jobs.into(),
    };
    let told = [(7, ["lint".to_owned(), String::new()].into())];
    RepoState {
        branch: branch.to_owned(),
        since: "2026-12-27T09:00:00Z".to_owned(),
        read_to: None,
        listed_at: Some(1_000),
        ci: [(7, true)].into(),
        live: Default::default(),
        seen: Default::default(),
        unread: vec![],
        workflows: [(7, ci)].into(),
        told: [("c1".to_owned(), told.into())].into(),
    }
}

fn budget(cycle: i64) -> Budget {
    Budget {
        cycle,
        branch: 2,
        look: 3,
        other: vec![4, 5],
    }
}

fn message(request: &str) -> NewMessage {
    NewMessage {
        coordinator: "c1".to_owned(),
        kind: MessageKind::Event,
        from_session: RUNTIME_SENDER.to_owned(),
        to_session: None,
        unit: None,
        request_id: request.to_owned(),
        reply_to: None,
        subject: "main_ci_failed".to_owned(),
        body: "{}".to_owned(),
        options: vec![],
        outcome: None,
        prs: vec![],
        event_type: Some("main_ci_failed".to_owned()),
    }
}

#[test]
fn state_and_requests_are_kept_apart_and_read_by_a_reopened_store() {
    for (dialect, db, _keep) in dialect_handles() {
        let first = store(&db);
        assert_eq!(first.load(REPO).unwrap(), (None, Budget::default()));
        first.save_requests(REPO, &budget(1), None).unwrap();
        let read = store(&db).load(REPO).unwrap();
        assert_eq!(read, (None, budget(1)), "no state before a list, {dialect}");
        let stored = first.save(REPO, &sample("main"), &[], 9).unwrap();
        assert_eq!(stored, Some(vec![]), "{dialect}");
        let read = store(&db).load(REPO).unwrap();
        assert_eq!(read, (Some(sample("main")), budget(1)), "{dialect}");
        first.save_requests(REPO, &budget(6), None).unwrap();
        let read = store(&db).load(REPO).unwrap();
        assert_eq!(read, (Some(sample("main")), budget(6)), "{dialect}");
        let learned = Some(&sample("trunk"));
        first.save_requests(REPO, &budget(7), learned).unwrap();
        let read = store(&db).load(REPO).unwrap();
        assert_eq!(read, (Some(sample("trunk")), budget(7)), "{dialect}");
        let other = store(&db).load("octo/other").unwrap();
        assert_eq!(other, (None, Budget::default()), "{dialect}");
    }
    let dir = tempfile::tempdir().unwrap();
    let open = || StoreHandle::open_sqlite(dir.path()).unwrap();
    store(&open()).save(REPO, &sample("main"), &[], 9).unwrap();
    let read = store(&open()).load(REPO).unwrap();
    assert_eq!(read, (Some(sample("main")), Budget::default()));
}

#[test]
fn a_state_and_its_events_are_kept_together_or_not_at_all() {
    for (dialect, db, _keep) in dialect_handles() {
        let store = store(&db);
        let events = [message("a"), message("b")];
        let stored = store.save(REPO, &sample("main"), &events, 9).unwrap();
        let ids: Vec<String> = stored
            .unwrap()
            .into_iter()
            .map(|m| m.message.request_id)
            .collect();
        assert_eq!(ids, ["a", "b"], "{dialect}");
        assert_eq!(messages(&db, "c1").len(), 2, "{dialect}");
        // "b" is there, so "c" and the state stay out with it.
        let events = [message("c"), message("b")];
        let stored = store.save(REPO, &sample("trunk"), &events, 9).unwrap();
        assert_eq!(stored, None, "{dialect}");
        assert_eq!(messages(&db, "c1").len(), 2, "{dialect}");
        let (state, _) = store.load(REPO).unwrap();
        assert_eq!(state, Some(sample("main")), "{dialect}");
    }
}

#[test]
fn a_state_that_cannot_be_read_is_an_error_and_stays() {
    for (dialect, db, _keep) in dialect_handles() {
        let sql = "INSERT INTO main_ci (tenant_id, repository, state, requests) \
                   VALUES ('default', 'octo/repo', '{\"branch\":1}', '{}')";
        let put = async { sqlx::query(sql).execute(db.pool()).await.map(|_| ()) };
        db.block_on(put).unwrap().unwrap();
        for _ in 0..2 {
            let read = store(&db).load(REPO);
            assert!(
                matches!(read, Err(StoreError::Corrupt { .. })),
                "{dialect}: {read:?}"
            );
        }
    }
}
