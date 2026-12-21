//! Durable coordinator messages in the store (#2778 M3, T037): migration 0023 on both dialects, the
//! conditional first-answer update, replay and `request_mismatch`, and rows that survive a reopen.

use std::sync::Arc;

use micold_core::orchestrator::message::{
    inbox, AnsweredBy, Insert, MessageKind, MessageStore, NewMessage, Outcome, PrRef, StatePatch,
};
use micold_core::orchestrator::TenantId;
use micold_daemon::orchestrator::db::messages::SqlMessageStore;
use micold_daemon::orchestrator::db::StoreHandle;

use super::store_support::dialect_handles;

fn store(handle: &Arc<StoreHandle>) -> SqlMessageStore {
    SqlMessageStore::new(handle.clone(), TenantId::default())
}

fn question(from: &str, request: &str) -> NewMessage {
    NewMessage {
        coordinator: "c1".into(),
        kind: MessageKind::Question,
        from_session: from.into(),
        to_session: None,
        unit: Some("u1".into()),
        request_id: request.into(),
        reply_to: None,
        subject: "Which base?".into(),
        body: "main or next".into(),
        options: vec!["main".into(), "next".into()],
        outcome: None,
        prs: vec![],
        event_type: None,
    }
}

#[test]
fn migration_0023_creates_both_tables_on_each_dialect() {
    for (dialect, handle, _keep) in dialect_handles() {
        let columns =
            super::store_support::tables_and_columns(&handle, dialect == "postgres");
        for (table, column) in [
            ("messages", "request_id"),
            ("messages", "event_type"),
            ("message_state", "answered_by"),
            ("message_state", "pointer_pending"),
        ] {
            assert!(
                columns.iter().any(|(t, c)| t == table && c == column),
                "{dialect}: {table}.{column}"
            );
        }
    }
}

#[test]
fn a_message_round_trips_and_a_replay_finds_its_row() {
    for (dialect, handle, _keep) in dialect_handles() {
        let s = store(&handle);
        let first = match s.insert(question("w1", "r1"), 10).unwrap() {
            Insert::New(m) => m,
            other => panic!("{dialect}: {other:?}"),
        };
        assert_eq!(
            s.insert(question("w1", "r1"), 11).unwrap(),
            Insert::Replay(first.clone()),
            "{dialect}"
        );
        let mut other = question("w1", "r1");
        other.body = "changed".into();
        assert_eq!(s.insert(other, 12).unwrap(), Insert::Mismatch, "{dialect}");
        let done = NewMessage {
            kind: MessageKind::Done,
            outcome: Some(Outcome::Succeeded),
            options: vec![],
            prs: vec![PrRef {
                project: "octo/app".into(),
                repository: "api".into(),
                number: 7,
            }],
            ..question("w1", "d1")
        };
        let second = match s.insert(done.clone(), 13).unwrap() {
            Insert::New(m) => m,
            other => panic!("{dialect}: {other:?}"),
        };
        assert!(second.seq > first.seq, "{dialect}");
        let all = s.list("c1").unwrap();
        assert_eq!(all.len(), 2, "{dialect}");
        assert_eq!(all[0].0, first, "{dialect}");
        assert_eq!(all[1].0.message, done, "{dialect}");
        assert!(s.list("other").unwrap().is_empty(), "{dialect}");
    }
}

#[test]
fn the_first_answer_wins_by_a_conditional_update() {
    for (dialect, handle, _keep) in dialect_handles() {
        let s = store(&handle);
        let Insert::New(q) = s.insert(question("w1", "r1"), 1).unwrap() else {
            panic!("{dialect}")
        };
        assert!(s
            .claim_answer(&q.id, &AnsweredBy::User("u1".into()), "a1")
            .unwrap());
        assert!(!s
            .claim_answer(&q.id, &AnsweredBy::Coordinator, "a2")
            .unwrap());
        let (_, state) = s.list("c1").unwrap().remove(0);
        assert_eq!(state.answered_by, Some(AnsweredBy::User("u1".into())), "{dialect}");
        assert_eq!(state.answer_id.as_deref(), Some("a1"), "{dialect}");
    }
}

#[test]
fn state_survives_a_reopen_and_a_set_time_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let id = {
        let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
        let s = store(&handle);
        let Insert::New(q) = s.insert(question("w1", "r1"), 1).unwrap() else {
            panic!()
        };
        let patch = StatePatch {
            escalated_at: Some(5),
            pointer_pending: Some(true),
            ..Default::default()
        };
        assert!(s.patch(&q.id, &patch).unwrap());
        let later = StatePatch {
            escalated_at: Some(9),
            ..Default::default()
        };
        assert!(s.patch(&q.id, &later).unwrap());
        assert!(!s.patch("missing", &later).unwrap());
        q.id
    };
    let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
    let all = store(&handle).list_all().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].0.id, id);
    assert_eq!(all[0].1.escalated_at, Some(5));
    assert!(all[0].1.pointer_pending);
    // Still in the coordinator's inbox after the restart, and listed once.
    assert_eq!(inbox(&all, None).questions.len(), 1);
}
