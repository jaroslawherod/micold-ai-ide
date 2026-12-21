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
        let columns = super::store_support::tables_and_columns(&handle, dialect == "postgres");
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
        assert_eq!(
            state.answered_by,
            Some(AnsweredBy::User("u1".into())),
            "{dialect}"
        );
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

mod service {
    use micold_core::orchestrator::message::{MemoryMessageStore, MessageStore};
    use micold_core::orchestrator::{
        CoordinatorId, MemoryUnitStore, NewUnit, UnitState, UnitStore,
    };
    use micold_daemon::orchestrator::messages::{
        close_coordinator, serve, session_ended, Caller, MessageEnv, Pointer,
    };
    use serde_json::{json, Value};

    struct World {
        messages: MemoryMessageStore,
        units: MemoryUnitStore,
    }

    impl World {
        fn new() -> Self {
            let w = Self {
                messages: MemoryMessageStore::default(),
                units: MemoryUnitStore::default(),
            };
            for (worktree, session) in [("feat", "w1"), ("fix", "w2")] {
                w.units
                    .start_unit(
                        NewUnit::new("remote:github.com/octo/app", worktree, "d1")
                            .unwrap()
                            .for_coordinator(CoordinatorId::new("c1"))
                            .with_session(session),
                    )
                    .unwrap();
            }
            w
        }

        fn env(&self, now: i64) -> MessageEnv<'_> {
            MessageEnv {
                messages: &self.messages,
                units: &self.units,
                now,
            }
        }

        fn worker(&self, session: &str) -> Caller {
            let unit = self
                .units
                .units()
                .unwrap()
                .into_iter()
                .find(|u| u.session_id.as_deref() == Some(session))
                .unwrap();
            Caller::Worker {
                unit: Box::new(unit),
                session: session.into(),
            }
        }

        fn call(
            &self,
            caller: &Caller,
            tool: &str,
            args: Value,
        ) -> Result<(Value, Vec<Pointer>), String> {
            serve(&self.env(10), caller, tool, &args.to_string()).map_err(|e| e.code)
        }
    }

    fn coordinator() -> Caller {
        Caller::Coordinator {
            id: "c1".into(),
            session: "cs".into(),
        }
    }

    #[test]
    fn ask_answer_and_read_once_with_one_pointer_per_batch() {
        let w = World::new();
        let ask = json!({"subject": "Base?", "body": "main or next", "request_id": "r1"});
        let (out, pointers) = w
            .call(&w.worker("w1"), "ask_coordinator", ask.clone())
            .unwrap();
        assert_eq!(out["request_id"], "r1");
        assert_eq!(pointers.len(), 1);
        assert_eq!(pointers[0].session, None);
        // A second message while the pointer is outstanding types none.
        let (_, more) = w
            .call(
                &w.worker("w2"),
                "ask_coordinator",
                json!({"subject": "Tests?"}),
            )
            .unwrap();
        assert!(more.is_empty());
        // Replay: same id and input is a no-op; other input is a mismatch.
        let (_, replay) = w.call(&w.worker("w1"), "ask_coordinator", ask).unwrap();
        assert!(replay.is_empty());
        let other = json!({"subject": "Other", "request_id": "r1"});
        assert_eq!(
            w.call(&w.worker("w1"), "ask_coordinator", other)
                .unwrap_err(),
            "request_mismatch"
        );
        let (inbox, _) = w.call(&coordinator(), "read_inbox", json!({})).unwrap();
        assert_eq!(inbox["questions"].as_array().unwrap().len(), 2);
        let (_, to_worker) = w
            .call(
                &coordinator(),
                "answer_question",
                json!({"request_id": "r1", "text": "main"}),
            )
            .unwrap();
        assert_eq!(to_worker[0].session.as_deref(), Some("w1"));
        assert_eq!(
            w.call(
                &coordinator(),
                "answer_question",
                json!({"request_id": "r1", "option": "next"})
            )
            .unwrap_err(),
            "already_answered"
        );
        // The worker reads it until it acks, then never again.
        let (got, _) = w.call(&w.worker("w1"), "read_inbox", json!({})).unwrap();
        let answers = got["answers"].as_array().unwrap().clone();
        assert_eq!(answers.len(), 1);
        assert_eq!(answers[0]["body"], "main");
        let (again, _) = w.call(&w.worker("w1"), "read_inbox", json!({})).unwrap();
        assert_eq!(again["answers"].as_array().unwrap().len(), 1);
        let id = answers[0]["id"].clone();
        let (after, _) = w
            .call(&w.worker("w1"), "read_inbox", json!({"ack": [id]}))
            .unwrap();
        assert!(after["answers"].as_array().unwrap().is_empty());
        // The other worker never sees it.
        let (other, _) = w.call(&w.worker("w2"), "read_inbox", json!({})).unwrap();
        assert!(other["answers"].as_array().unwrap().is_empty());
    }

    #[test]
    fn an_answer_after_done_is_a_notice_for_the_coordinator() {
        let w = World::new();
        w.call(
            &w.worker("w1"),
            "ask_coordinator",
            json!({"subject": "Q", "request_id": "r1"}),
        )
        .unwrap();
        w.call(
            &w.worker("w1"),
            "report_done",
            json!({"outcome": "succeeded", "body": "ok", "prs": [{"number": 4}]}),
        )
        .unwrap();
        w.call(
            &coordinator(),
            "answer_question",
            json!({"request_id": "r1", "text": "late"}),
        )
        .unwrap();
        let (worker, _) = w.call(&w.worker("w1"), "read_inbox", json!({})).unwrap();
        assert!(worker["answers"].as_array().unwrap().is_empty());
        let (coord, _) = w.call(&coordinator(), "read_inbox", json!({})).unwrap();
        assert_eq!(coord["notices"].as_array().unwrap().len(), 1);
        assert_eq!(coord["notices"][0]["answer"], "late");
        let dones = coord["dones"].as_array().unwrap();
        assert_eq!(dones.len(), 1);
        assert_eq!(dones[0]["prs"][0]["repository"], "app");
        assert_eq!(dones[0]["prs"][0]["number"], 4);
    }

    #[test]
    fn a_session_end_after_done_leaves_the_unit_running_and_close_unit_ends_it() {
        let w = World::new();
        w.call(
            &w.worker("w1"),
            "report_done",
            json!({"outcome": "succeeded", "body": ""}),
        )
        .unwrap();
        let Caller::Worker { unit, .. } = w.worker("w1") else {
            panic!()
        };
        assert_eq!(
            session_ended(&w.env(11), &unit, UnitState::Stopped).unwrap(),
            None
        );
        w.call(&coordinator(), "close_unit", json!({"session": "w1"}))
            .unwrap();
        let Caller::Worker { unit, .. } = w.worker("w1") else {
            panic!()
        };
        assert_eq!(unit.record.state, UnitState::Done);
        assert_eq!(
            w.call(&coordinator(), "close_unit", json!({"session": "nope"}))
                .unwrap_err(),
            "not_found"
        );
    }

    #[test]
    fn asker_gone_and_removal_close_questions() {
        let w = World::new();
        w.call(
            &w.worker("w1"),
            "ask_coordinator",
            json!({"subject": "Q", "request_id": "r1"}),
        )
        .unwrap();
        w.call(
            &w.worker("w2"),
            "ask_coordinator",
            json!({"subject": "Q", "request_id": "r2"}),
        )
        .unwrap();
        let Caller::Worker { unit, .. } = w.worker("w1") else {
            panic!()
        };
        assert_eq!(
            session_ended(&w.env(11), &unit, UnitState::Stopped).unwrap(),
            Some(UnitState::Stopped)
        );
        assert_eq!(
            w.call(
                &coordinator(),
                "answer_question",
                json!({"request_id": "r1", "text": "x"})
            )
            .unwrap_err(),
            "question_closed"
        );
        close_coordinator(&w.env(12), "c1").unwrap();
        let states: Vec<_> = w.messages.list("c1").unwrap();
        assert!(states.iter().all(|(_, s)| s.asker_gone_at.is_some()));
        let Caller::Worker { unit, .. } = w.worker("w2") else {
            panic!()
        };
        assert_eq!(unit.record.state, UnitState::Done);
    }

    #[test]
    fn role_rows_refuse_the_wrong_caller() {
        let w = World::new();
        assert_eq!(
            w.call(&coordinator(), "ask_coordinator", json!({"subject": "x"}))
                .unwrap_err(),
            "coordinator_ask"
        );
        assert_eq!(
            w.call(&w.worker("w1"), "close_unit", json!({"session": "w2"}))
                .unwrap_err(),
            "worker_answer"
        );
        assert_eq!(
            w.call(
                &w.worker("w1"),
                "ask_coordinator",
                json!({"subject": "x".repeat(201)})
            )
            .unwrap_err(),
            "too_large"
        );
    }
}
