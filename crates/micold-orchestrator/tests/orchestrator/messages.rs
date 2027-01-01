//! ci-reads: no test files
//!
//! Durable coordinator messages in the store (#2778 M3, T037): migration 0023 on both dialects, the
//! conditional first-answer update, replay and `request_mismatch`, and rows that survive a reopen.

use std::sync::Arc;

use micold_core::coordination::message::{
    inbox, AnsweredBy, Insert, MessageKind, MessageStore, NewMessage, Outcome, PrRef, StatePatch,
};
use micold_core::fleet::record::TenantId;
use micold_orchestrator::coordination::messages_store::SqlMessageStore;
use micold_orchestrator::platform::store::StoreHandle;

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

#[test]
fn a_closed_question_cannot_be_claimed() {
    for (dialect, handle, _keep) in dialect_handles() {
        let s = store(&handle);
        for (request, patch) in [
            (
                "gone",
                StatePatch {
                    asker_gone_at: Some(3),
                    ..Default::default()
                },
            ),
            (
                "dismissed",
                StatePatch {
                    dismissed_at: Some(3),
                    ..Default::default()
                },
            ),
        ] {
            let Insert::New(q) = s.insert(question("w1", request), 1).unwrap() else {
                panic!("{dialect}")
            };
            assert!(s.patch(&q.id, &patch).unwrap());
            assert!(
                !s.claim_answer(&q.id, &AnsweredBy::Coordinator, "a1")
                    .unwrap(),
                "{dialect}: {request}"
            );
        }
    }
}

mod service {
    use micold_core::coordination::message::{MemoryMessageStore, MessageStore, StatePatch};
    use micold_core::coordination::unit::{CoordinatorId, NewUnit, UnitState};
    use micold_core::fleet::store::{MemoryUnitStore, UnitStore};
    use micold_orchestrator::coordination::messages::{
        ask_each, child_page, child_rows, close_coordinator, mark_lost, mark_prompting, serve,
        session_ended, settle_exited, tell_away, Answers, Caller, LostWatch, MessageEnv, Pointer,
        PARENT_INPUT, PARENT_INPUT_EVENT,
    };
    use serde_json::{json, Value};

    use micold_core::fleet::record::TenantId;
    use micold_orchestrator::coordination::outbox::Outbox;
    use micold_orchestrator::coordination::queue::QueueEnv;
    use micold_orchestrator::coordination::queue_store::SqlQueueStore;
    use micold_orchestrator::platform::store::StoreHandle;

    struct World {
        messages: MemoryMessageStore,
        units: MemoryUnitStore,
        queue: SqlQueueStore,
        outbox: Outbox,
        _dir: tempfile::TempDir,
    }

    impl World {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
            let w = Self {
                messages: MemoryMessageStore::default(),
                units: MemoryUnitStore::default(),
                queue: SqlQueueStore::new(handle, TenantId::default()),
                outbox: Outbox::default(),
                _dir: dir,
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

        /// The board, which has no task: none of these workers was started for one.
        fn queue_env<'a>(&'a self, messages: &'a dyn MessageStore) -> QueueEnv<'a> {
            QueueEnv {
                queue: &self.queue,
                messages,
                units: &self.units,
                outbox: &self.outbox,
                now: 10,
                yields_to: None,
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
            let env = self.queue_env(&self.messages);
            serve(&env, caller, tool, &args.to_string()).map_err(|e| e.code)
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
        // Its line was typed, which marks it.
        let id = w.messages.list("c1").unwrap()[0].0.id.clone();
        let typed = StatePatch {
            pointer_pending: Some(true),
            ..Default::default()
        };
        w.messages.patch(&id, &typed).unwrap();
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
    fn two_workers_with_the_same_request_id_do_not_collide() {
        let w = World::new();
        let ask = json!({"subject": "Base?", "request_id": "q1"});
        w.call(&w.worker("w1"), "ask_coordinator", ask.clone())
            .unwrap();
        // The second worker's question would be ambiguous to answer by request id: refused.
        assert_eq!(
            w.call(&w.worker("w2"), "ask_coordinator", ask).unwrap_err(),
            "request_mismatch"
        );
        let (_, to_worker) = w
            .call(
                &coordinator(),
                "answer_question",
                json!({"request_id": "q1", "text": "main"}),
            )
            .unwrap();
        assert_eq!(to_worker[0].session.as_deref(), Some("w1"));
        let (got, _) = w.call(&w.worker("w1"), "read_inbox", json!({})).unwrap();
        assert_eq!(got["answers"][0]["body"], "main");
    }

    /// A store whose rows fail to insert when the function says so.
    struct Failing(
        MemoryMessageStore,
        fn(&micold_core::coordination::message::NewMessage) -> bool,
    );

    impl MessageStore for Failing {
        fn insert(
            &self,
            message: micold_core::coordination::message::NewMessage,
            now: i64,
        ) -> Result<micold_core::coordination::message::Insert, micold_core::fleet::store::StoreError>
        {
            if self.1(&message) {
                return Err(micold_core::fleet::store::StoreError::Unavailable {
                    target: "test".into(),
                    reason: "down".into(),
                });
            }
            self.0.insert(message, now)
        }
        fn list(
            &self,
            c: &str,
        ) -> Result<
            Vec<(
                micold_core::coordination::message::StoredMessage,
                micold_core::coordination::message::MessageState,
            )>,
            micold_core::fleet::store::StoreError,
        > {
            self.0.list(c)
        }
        fn list_all(
            &self,
        ) -> Result<
            Vec<(
                micold_core::coordination::message::StoredMessage,
                micold_core::coordination::message::MessageState,
            )>,
            micold_core::fleet::store::StoreError,
        > {
            self.0.list_all()
        }
        fn patch(
            &self,
            id: &str,
            patch: &micold_core::coordination::message::StatePatch,
        ) -> Result<bool, micold_core::fleet::store::StoreError> {
            self.0.patch(id, patch)
        }
        fn mark(
            &self,
            ids: &[String],
            patch: &micold_core::coordination::message::StatePatch,
        ) -> Result<(), micold_core::fleet::store::StoreError> {
            self.0.mark(ids, patch)
        }
        fn claim_answer(
            &self,
            id: &str,
            by: &micold_core::coordination::message::AnsweredBy,
            answer_id: &str,
        ) -> Result<bool, micold_core::fleet::store::StoreError> {
            self.0.claim_answer(id, by, answer_id)
        }
        fn release_answer(
            &self,
            id: &str,
            answer_id: &str,
        ) -> Result<bool, micold_core::fleet::store::StoreError> {
            self.0.release_answer(id, answer_id)
        }
    }

    #[test]
    fn a_failed_answer_store_leaves_the_question_open() {
        let w = World::new();
        let failing = Failing(MemoryMessageStore::default(), |m| {
            m.kind == micold_core::coordination::message::MessageKind::Answer
        });
        let env = w.queue_env(&failing);
        let ask = json!({"subject": "Base?", "request_id": "q1"}).to_string();
        serve(&env, &w.worker("w1"), "ask_coordinator", &ask).unwrap();
        let answer = json!({"request_id": "q1", "text": "main"}).to_string();
        assert!(serve(&env, &coordinator(), "answer_question", &answer).is_err());
        let all = failing.list("c1").unwrap();
        assert_eq!(all[0].1.answered_by, None);
        assert_eq!(all[0].1.answer_id, None);
    }

    /// T069 journey: a worker holds its run on its question's request id, so the answer it reads
    /// (and a late answer's notice) names that id, not the stored reply's key.
    #[test]
    fn an_answer_names_the_question_request_id_it_answers() {
        let w = World::new();
        let ask = json!({"subject": "Base?", "request_id": "rq-journey-1"});
        w.call(&w.worker("w1"), "ask_coordinator", ask).unwrap();
        let (_, pointers) = w
            .call(
                &coordinator(),
                "answer_question",
                json!({"request_id": "rq-journey-1", "option": "main"}),
            )
            .unwrap();
        assert_eq!(pointers.len(), 1);
        assert_eq!(pointers[0].session.as_deref(), Some("w1"));
        let (got, _) = w.call(&w.worker("w1"), "read_inbox", json!({})).unwrap();
        assert_eq!(got["answers"][0]["request_id"], "rq-journey-1");
        assert_eq!(got["answers"][0]["body"], "main");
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
        assert_eq!(coord["notices"][0]["request_id"], "r1");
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

    /// #2778 M4 T049 (FR-020, FR-025): one row per unit, its state, question and PRs.
    #[test]
    fn children_carry_state_question_and_prs() {
        use micold_core::platform::client_api::messages::ChildState;
        let w = World::new();
        let state = |unit: &str| {
            let rows = child_rows(&w.env(0), &["c1".to_owned()], &Default::default()).unwrap();
            let row = rows
                .into_iter()
                .find(|r| r.session.as_deref() == Some(unit))
                .unwrap();
            (row.state, row.question, row.prs, row.last_activity)
        };
        assert_eq!(state("w1").0, ChildState::Working);
        assert_eq!(state("w1").3, 0);
        w.call(
            &w.worker("w1"),
            "ask_coordinator",
            json!({"subject": "Base?", "request_id": "r1"}),
        )
        .unwrap();
        assert_eq!(state("w1").0, ChildState::Working);
        assert_eq!(state("w1").1.as_deref(), Some("r1"));
        w.call(
            &coordinator(),
            "escalate_question",
            json!({"request_id": "r1"}),
        )
        .unwrap();
        assert_eq!(state("w1").0, ChildState::WaitingOnUser);
        assert_eq!(state("w2").0, ChildState::Working);
        w.call(
            &w.worker("w2"),
            "report_done",
            json!({"outcome": "succeeded", "body": "", "prs": [{"number": 12}]}),
        )
        .unwrap();
        let (got, _, prs, at) = state("w2");
        assert_eq!(got, ChildState::ReadyForReview);
        assert_eq!((prs[0].repository.as_str(), prs[0].number), ("app", 12));
        assert_eq!(at, 10);
        w.call(&coordinator(), "close_unit", json!({"session": "w2"}))
            .unwrap();
        assert_eq!(state("w2").0, ChildState::Done);
        assert!(
            child_rows(&w.env(0), &["c2".to_owned()], &Default::default())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn children_page_by_unit_cursor() {
        let w = World::new();
        let rows = child_rows(&w.env(0), &["c1".to_owned()], &Default::default()).unwrap();
        let (page, next) = child_page(rows.clone(), None);
        assert_eq!((page.len(), next), (2, None));
        let (rest, _) = child_page(rows.clone(), Some(&rows[0].unit));
        assert_eq!(rest, vec![rows[1].clone()]);
        // A cursor naming a unit no longer listed ends the listing, never restarts it.
        assert_eq!(child_page(rows, Some("gone")), (Vec::new(), None));
    }

    #[test]
    fn a_child_whose_session_shows_a_permission_prompt_waits_on_the_user() {
        use micold_core::platform::client_api::messages::ChildState;
        let w = World::new();
        let mut rows = child_rows(&w.env(0), &["c1".to_owned()], &Default::default()).unwrap();
        let prompting = rows[0].session.clone().unwrap();
        mark_prompting(&mut rows, |s| s == prompting);
        assert_eq!(rows[0].state, ChildState::WaitingOnUser);
        assert_ne!(rows[1].state, ChildState::WaitingOnUser);
    }

    #[test]
    fn a_worker_that_exits_by_itself_is_stopped_and_its_question_closed() {
        let w = World::new();
        w.call(
            &w.worker("w1"),
            "ask_coordinator",
            json!({"subject": "Q", "request_id": "r1"}),
        )
        .unwrap();
        w.call(
            &w.worker("w2"),
            "report_done",
            json!({"outcome": "succeeded"}),
        )
        .unwrap();
        let stopped = vec!["w1".to_owned(), "w2".to_owned(), "other".to_owned()];
        let changed = settle_exited(&w.env(11), &stopped, &Default::default()).unwrap();
        let Caller::Worker { unit, .. } = w.worker("w1") else {
            panic!()
        };
        assert_eq!(changed, vec![unit.record.id.as_str().to_owned()]);
        assert_eq!(unit.record.state, UnitState::Stopped);
        // w2 reported done: it stays `running` for close_unit (FR-026).
        let Caller::Worker { unit, .. } = w.worker("w2") else {
            panic!()
        };
        assert_eq!(unit.record.state, UnitState::Running);
        assert_eq!(
            w.call(
                &coordinator(),
                "answer_question",
                json!({"request_id": "r1", "text": "x"})
            )
            .unwrap_err(),
            "question_closed"
        );
        // A second pass changes nothing.
        assert!(settle_exited(&w.env(12), &stopped, &Default::default())
            .unwrap()
            .is_empty());
    }

    /// A snapshot with daemon `d1` in `status` (absent: `None`) and no session.
    fn seen(
        status: Option<micold_core::platform::client_api::messages::DaemonStatus>,
    ) -> micold_core::platform::client_api::messages::Snapshot {
        use micold_core::platform::client_api::messages::{Daemon, Snapshot};
        let daemon = |status| Daemon {
            id: "d1".into(),
            name: "d1".into(),
            status,
        };
        Snapshot {
            daemons: status.map(daemon).into_iter().collect(),
            ..Snapshot::default()
        }
    }

    fn sessions(ids: &[&str]) -> std::collections::BTreeSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    /// `d1` answered that it holds `ids`.
    fn holds(ids: &[&str]) -> Answers {
        [("d1".to_owned(), sessions(ids))].into()
    }

    #[test]
    fn a_session_is_lost_when_missing_twice_on_a_daemon_that_answers_or_is_removed() {
        use micold_core::platform::client_api::messages::DaemonStatus;
        let w = World::new();
        let units = w.units.units().unwrap();
        let both = sessions(&["w1", "w2"]);
        let (none, silent) = (holds(&[]), Answers::new());
        for (status, answered) in [(Some(DaemonStatus::Online), &none), (None, &silent)] {
            let snapshot = seen(status);
            let mut watch = LostWatch::default();
            // The first look may lag a start.
            assert!(watch.look(&snapshot, &units, answered, 0).is_empty());
            assert_eq!(watch.look(&snapshot, &units, answered, 10), both);
            assert_eq!(watch.look(&snapshot, &units, answered, 20), both);
        }
        // An online daemon that does not answer, or waits for an update, tells nothing.
        let online = seen(Some(DaemonStatus::Online));
        let mut watch = LostWatch::default();
        for now in 0..5 {
            assert!(watch.look(&online, &units, &silent, now).is_empty());
        }
        assert!(watch.look(&online, &units, &none, 5).is_empty());
        assert!(watch.look(&online, &units, &silent, 6).is_empty());
        assert_eq!(watch.look(&online, &units, &none, 7), both);
        let old = seen(Some(DaemonStatus::NeedsUpdate));
        for now in [0, 10_000, 20_000] {
            assert!(watch.look(&old, &units, &silent, now).is_empty());
        }
    }

    /// #2823: the list timed out, so the snapshot holds no session of an online daemon, which then
    /// answers that it holds one: that one is not lost, however often it happens, and an earlier
    /// miss of it no longer counts.
    #[test]
    fn a_session_its_daemon_still_holds_is_never_lost_when_the_list_misses_it() {
        use micold_core::platform::client_api::messages::DaemonStatus;
        let w = World::new();
        let units = w.units.units().unwrap();
        let online = seen(Some(DaemonStatus::Online));
        let mut watch = LostWatch::default();
        assert!(watch.look(&online, &units, &holds(&[]), 0).is_empty());
        for now in 1..4 {
            let lost = watch.look(&online, &units, &holds(&["w1"]), now);
            assert_eq!(lost, sessions(&["w2"]), "look {now}");
        }
        let lost = watch.look(&online, &units, &holds(&[]), 4);
        assert_eq!(lost, sessions(&["w2"]), "w1 is missing once");
    }

    /// #2823: a daemon that stays offline for good loses its sessions; one back within 15 minutes,
    /// as a pod after a slow restart of the stack, keeps them.
    #[test]
    fn a_session_of_an_offline_daemon_is_lost_only_past_the_resume_window() {
        use micold_core::platform::client_api::messages::DaemonStatus;
        let w = World::new();
        let units = w.units.units().unwrap();
        let silent = Answers::new();
        let mut offline = seen(Some(DaemonStatus::Offline));
        offline.provisioned = serde_json::from_value(json!([{"id":"d1","name":"d1",
            "kind":"kubernetes","desired":"running","state":"running"}]))
        .unwrap();
        let mut watch = LostWatch::default();
        assert!(watch.look(&offline, &units, &silent, 1_000).is_empty());
        assert!(watch.look(&offline, &units, &silent, 1_900).is_empty());
        // Back for one look: the clock starts again.
        let back = seen(Some(DaemonStatus::Online));
        let held = holds(&["w1", "w2"]);
        assert!(watch.look(&back, &units, &held, 1_901).is_empty());
        assert!(watch.look(&offline, &units, &silent, 2_000).is_empty());
        assert!(watch.look(&offline, &units, &silent, 2_900).is_empty());
        let lost = watch.look(&offline, &units, &silent, 2_901);
        assert_eq!(lost, sessions(&["w1", "w2"]));
    }

    /// #2995 FR-038: the workers on a daemon that holds several are told as unreachable once it is
    /// away for longer than a restart takes, and as back when it answers, over a restart of the
    /// orchestrator too; those of their own pod, or on their coordinator's daemon, are not told here.
    #[test]
    fn workers_on_a_shared_daemon_are_told_as_unreachable_and_back_once() {
        use micold_core::coordination::wake::first_line;
        use micold_core::platform::client_api::messages::{DaemonStatus, Session, Snapshot};
        use micold_orchestrator::coordination::unit_supervision::About;
        let w = World::new();
        let units = w.units.units().unwrap();
        let offline = seen(Some(DaemonStatus::Offline));
        let mut online = seen(Some(DaemonStatus::Online));
        online.sessions = ["w1", "w2"]
            .into_iter()
            .map(|id| -> Session {
                serde_json::from_value(json!({
                    "id": id, "location_id": "l", "name": "n", "kind": "structured",
                    "state": "idle", "reachable": true,
                }))
                .unwrap()
            })
            .collect();
        let look = |watch: &mut LostWatch, snapshot: &Snapshot, now: i64| {
            watch.look(snapshot, &units, &Answers::new(), now);
            let elsewhere = |u: &micold_core::coordination::unit::StoredUnit| {
                u.session_id.as_deref() == Some("w2")
            };
            let about = |_: &_| {
                Some(About {
                    reference: "app / feat".into(),
                    task: Some("t".into()),
                    ..About::default()
                })
            };
            tell_away(&w.env(now), watch, snapshot, &units, &elsewhere, &about)
        };
        let told = || -> Vec<String> {
            let all = w.messages.list("c1").unwrap().into_iter();
            all.map(|(m, _)| m.message.event_type.unwrap()).collect()
        };
        let mut watch = LostWatch::default();
        // A restart that ends within the bound is not told.
        assert!(look(&mut watch, &offline, 0).is_empty());
        assert!(look(&mut watch, &offline, 180).is_empty());
        assert!(look(&mut watch, &online, 190).is_empty());
        look(&mut watch, &offline, 200);
        assert!(look(&mut watch, &offline, 380).is_empty());
        assert!(told().is_empty());
        assert!(look(&mut watch, &offline, 381).is_empty());
        let wakes = |now| first_line(&w.messages.list("c1").unwrap(), now);
        assert_eq!(
            (wakes(441), wakes(442)),
            (false, true),
            "it wakes the coordinator after its minute (#3230)"
        );
        look(&mut watch, &offline, 391);
        assert_eq!(
            told(),
            ["worker_unreachable"],
            "only the one that is told here"
        );
        // A new orchestrator starts its clock again.
        let mut watch = LostWatch::default();
        look(&mut watch, &offline, 400);
        look(&mut watch, &offline, 600);
        assert_eq!(told().len(), 1);
        let mut watch = LostWatch::default();
        look(&mut watch, &online, 610);
        look(&mut watch, &online, 620);
        assert_eq!(told(), ["worker_unreachable", "worker_back"]);
        let (message, _) = w.messages.list("c1").unwrap().remove(1);
        let body: Value = serde_json::from_str(&message.message.body).unwrap();
        assert_eq!(
            (&body["task"], &body["ref"]),
            (&json!("t"), &json!("app / feat"))
        );
        // Away again: told again.
        look(&mut watch, &offline, 700);
        look(&mut watch, &offline, 881);
        assert_eq!(told().len(), 3);
    }

    /// #2904 FR-018: what the board reads of the daemons: away past the bound, whoever works there and
    /// however long its workers are kept; nothing of one that waits for its update.
    #[test]
    fn a_daemon_counts_as_away_after_three_minutes_and_not_while_it_waits_for_an_update() {
        use micold_core::platform::client_api::messages::DaemonStatus;
        let w = World::new();
        let units = w.units.units().unwrap();
        let mut watch = LostWatch::default();
        watch.keep(sessions(&["d1"]));
        let mut at = |status, units: &[_], now| {
            let snapshot = seen(status);
            watch.look(&snapshot, units, &Answers::new(), now);
            let looks = watch.daemons(&snapshot, now);
            (looks.online.contains("d1"), looks.away.contains("d1"))
        };
        let (offline, online) = (Some(DaemonStatus::Offline), Some(DaemonStatus::Online));
        assert_eq!(at(online, &units, 0), (true, false));
        // Also with no worker that is live there.
        assert_eq!(at(offline, &[], 10), (false, false));
        assert_eq!(at(offline, &units, 190), (false, false));
        assert_eq!(at(offline, &units, 191), (false, true));
        let updates = Some(DaemonStatus::NeedsUpdate);
        assert_eq!(at(updates, &units, 192), (false, false));
        assert_eq!(at(online, &units, 193), (true, false));
        // Its record is gone, and with it what told that it is offline.
        assert_eq!(at(None, &units, 200), (false, false));
        assert_eq!(at(None, &units, 381), (false, true));
        assert_eq!(at(None, &[], 382), (false, false));
        let gone = seen(None);
        watch.look(&gone, &units, &Answers::new(), 400);
        watch.look(&gone, &units, &Answers::new(), 700);
        let told = tell_away(&w.env(700), &watch, &gone, &units, &|_| false, &|_| {
            panic!("nobody is told of a daemon without a record")
        });
        assert!(told.is_empty());
    }

    /// #2995: a unit that cannot be told of takes no message from the others.
    #[test]
    fn one_worker_that_cannot_be_told_of_silences_no_other() {
        use micold_core::platform::client_api::messages::DaemonStatus;
        let w = World::new();
        let other = NewUnit::new("remote:github.com/octo/app", "last", "d1").unwrap();
        let other = other.for_coordinator(CoordinatorId::new("c2"));
        w.units.start_unit(other.with_session("w3")).unwrap();
        let units = w.units.units().unwrap();
        let failing = Failing(MemoryMessageStore::default(), |m| {
            m.request_id.contains(":away:") && m.coordinator == "c2"
        });
        let offline = seen(Some(DaemonStatus::Offline));
        let mut watch = LostWatch::default();
        watch.look(&offline, &units, &Answers::new(), 0);
        let env = MessageEnv {
            messages: &failing,
            units: &w.units,
            now: 181,
        };
        let about = |_: &_| Some(Default::default());
        tell_away(&env, &watch, &offline, &units, &|_| false, &about);
        let told = |coordinator| failing.list(coordinator).unwrap().len();
        assert_eq!((told("c1"), told("c2")), (2, 0));
    }

    /// BUG-2829: where unlinked daemons are kept, a unit is never ended for its daemon being offline,
    /// however long; one whose daemon is gone still is.
    #[test]
    fn a_kept_daemon_offline_for_good_ends_no_unit() {
        use micold_core::platform::client_api::messages::DaemonStatus;
        let w = World::new();
        let units = w.units.units().unwrap();
        let silent = Answers::new();
        let offline = seen(Some(DaemonStatus::Offline));
        let mut watch = LostWatch::default();
        watch.keep(["d1".to_owned()].into());
        for now in [0, 901, 10_000, 1_000_000] {
            assert!(watch.look(&offline, &units, &silent, now).is_empty());
        }
        let gone = seen(None);
        assert!(watch.look(&gone, &units, &silent, 1_000_001).is_empty());
        let lost = watch.look(&gone, &units, &silent, 1_000_002);
        assert_eq!(lost, sessions(&["w1", "w2"]));
        // A daemon with no instance (a static or linked one) is not kept because another is.
        watch.keep(["d2".to_owned()].into());
        assert!(watch.look(&offline, &units, &silent, 2_000_000).is_empty());
        let lost = watch.look(&offline, &units, &silent, 2_000_901);
        assert_eq!(lost, sessions(&["w1", "w2"]));
    }

    /// #2823: a daemon that never answers holds the watch up for one deadline, however many there
    /// are, and counts as not having answered; the others' answers are kept.
    #[tokio::test(start_paused = true)]
    async fn a_daemon_that_never_answers_delays_the_others_by_one_deadline() {
        use futures_util::future::{pending, ready, FutureExt};
        let deadline = std::time::Duration::from_secs(2);
        let began = tokio::time::Instant::now();
        let asks = [
            ("hangs".to_owned(), pending().boxed()),
            ("answers".to_owned(), ready(Some(1)).boxed()),
            ("fails".to_owned(), ready(None).boxed()),
            ("hangs-too".to_owned(), pending().boxed()),
        ];
        let answered = ask_each(asks, deadline).await;
        assert_eq!(answered, [("answers".to_owned(), 1)].into());
        assert_eq!(began.elapsed(), deadline);
    }

    #[test]
    fn a_lost_worker_that_would_show_working_shows_stopped() {
        use micold_core::platform::client_api::messages::ChildState;
        let w = World::new();
        w.call(
            &w.worker("w2"),
            "report_done",
            json!({"outcome": "succeeded", "body": "", "prs": [{"number": 12}]}),
        )
        .unwrap();
        let mut rows = child_rows(&w.env(0), &["c1".to_owned()], &Default::default()).unwrap();
        mark_lost(&mut rows, |_| false);
        assert_eq!(rows[0].state, ChildState::Working);
        mark_lost(&mut rows, |_| true);
        assert_eq!(rows[0].state, ChildState::Stopped);
        // Its pull request still waits for a review.
        assert_eq!(rows[1].state, ChildState::ReadyForReview);
    }

    #[test]
    fn send_parent_input_is_recorded_as_history_not_an_inbox_item() {
        let w = World::new();
        let (out, pointers) = w
            .call(&w.worker("w1"), PARENT_INPUT, json!({"text": "rebased"}))
            .unwrap();
        assert!(pointers.is_empty(), "the text was typed already");
        let all = w.messages.list("c1").unwrap();
        let (m, state) = all.iter().find(|(m, _)| m.id == out["id"]).unwrap();
        assert_eq!(m.message.event_type.as_deref(), Some(PARENT_INPUT_EVENT));
        assert_eq!(m.message.body, "rebased");
        assert_eq!(m.message.from_session, "w1");
        assert!(state.acked_at.is_some());
        let (coord, _) = w.call(&coordinator(), "read_inbox", json!({})).unwrap();
        assert!(
            coord["events"].as_array().is_none_or(Vec::is_empty),
            "{coord}"
        );
        // A later question still gets its pointer.
        let (_, pointers) = w
            .call(&w.worker("w1"), "ask_coordinator", json!({"subject": "Q"}))
            .unwrap();
        assert_eq!(pointers.len(), 1);
        assert_eq!(
            w.call(&coordinator(), PARENT_INPUT, json!({"text": "x"}))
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

/// The user's side over `/api/ws` (#2778 M3, T037, T042): `list_questions` a read,
/// `answer_question` and `dismiss_question` writes a viewer is forbidden; each refusal typed.
mod ws {
    use std::path::Path;
    use std::time::Duration;

    use micold_core::access::auth::Role;
    use micold_core::coordination::message::MessageStore;
    use micold_core::coordination::queue::Enqueue;
    use micold_core::coordination::unit::{CoordinatorId, NewUnit};
    use micold_core::fleet::record::TenantId;
    use micold_core::fleet::store::UnitStore;
    use micold_orchestrator::coordination::messages_store::SqlMessageStore;
    use micold_orchestrator::coordination::queue_store::SqlQueueStore;
    use micold_orchestrator::coordination::units_store::SqlUnitStore;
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

    /// A coordinator on `A` with one question `q1` stored for it; its id.
    async fn seeded(api: &Api, ws: &mut Ws) -> String {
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
        tokio::task::spawn_blocking(move || {
            let store = SqlMessageStore::new(
                StoreHandle::open_sqlite(&data).unwrap(),
                TenantId::default(),
            );
            let mut q = super::question("w1", "q1");
            q.coordinator = coordinator;
            store.insert(q, 5).unwrap();
        })
        .await
        .unwrap();
        id
    }

    fn refused(reply: &Value, reason: &str) {
        assert_eq!(reply["type"], "error", "{reply}");
        assert_eq!(reply["reason"], reason, "{reply}");
    }

    /// #2778 M4 T049: `list_children` answers `children`; an unknown coordinator is `not_found`.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_user_lists_a_coordinators_children() {
        let api = start(Role::Owner).await;
        let mut ws = api.client().await;
        let coordinator = seeded(&api, &mut ws).await;
        let listed = ws
            .ask(json!({"id":3,"type":"list_children","coordinator":coordinator}))
            .await;
        assert_eq!(listed["type"], "children", "{listed}");
        assert_eq!(listed["children"], json!([]), "{listed}");
        refused(
            &ws.ask(json!({"id":4,"type":"list_children","coordinator":"nobody"}))
                .await,
            "not_found",
        );
    }

    /// The snapshot a window that opens now gets, once `ready` holds of it: the feed follows a
    /// change, it does not come with the answer.
    async fn snapshot_when(api: &Api, ready: impl Fn(&Value) -> bool) -> Value {
        let mut last = Value::Null;
        for _ in 0..200 {
            let mut ws = api.client().await;
            last = ws.ask(json!({"id":90,"type":"subscribe"})).await["snapshot"].clone();
            if ready(&last) {
                return last;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{last}");
    }

    /// #3032: a removed coordinator's workers and questions reach no client, its tasks stay on
    /// the boards (#3031), and its name is free again.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_removed_coordinator_leaves_nothing_behind_and_frees_its_name() {
        let api = start(Role::Owner).await;
        let mut ws = api.client().await;
        let coordinator = seeded(&api, &mut ws).await;
        let data = api.orchestrator.dir.path().to_path_buf();
        let owner = coordinator.clone();
        tokio::task::spawn_blocking(move || {
            let handle = StoreHandle::open_sqlite(&data).unwrap();
            let worker = NewUnit::new(A, "feat", "d1")
                .unwrap()
                .for_coordinator(CoordinatorId::new(owner.as_str()))
                .with_session("w1".to_owned());
            SqlUnitStore::new(handle.clone(), TenantId::default())
                .start_unit(worker)
                .unwrap();
            let task = Enqueue {
                project: A,
                title: "one",
                brief: "do it",
                after: None,
            };
            SqlQueueStore::new(handle, TenantId::default())
                .enqueue(&owner, task, &[A.to_owned()], 10)
                .unwrap()
                .unwrap();
        })
        .await
        .unwrap();
        let rows = |snapshot: &Value, list: &str| snapshot[list].as_array().unwrap().len();
        const GONE: [&str; 3] = ["coordinators", "children", "questions"];
        snapshot_when(&api, |s| {
            GONE.iter().all(|list| rows(s, list) == 1) && rows(s, "tasks") == 1
        })
        .await;

        let removed = ws
            .ask(json!({"id":3,"type":"remove_coordinator","coordinator":coordinator}))
            .await;
        assert_eq!(removed["runtime"]["state"], "removed", "{removed}");

        let after = snapshot_when(&api, |s| GONE.iter().all(|list| rows(s, list) == 0)).await;
        assert_eq!(rows(&after, "tasks"), 1, "{after}");
        for (id, kind) in [(4, "list_children"), (5, "list_prs"), (6, "list_questions")] {
            let ask = json!({"id":id,"type":kind,"coordinator":coordinator});
            refused(&ws.ask(ask).await, "not_found");
        }
        refused(
            &ws.ask(json!({"id":7,"type":"answer_question","request_id":"q1","text":"a"}))
                .await,
            "not_found",
        );
        let again = ws
            .ask(json!({"id":8,"type":"create_coordinator","name":"api","projects":[A]}))
            .await;
        assert_eq!(again["coordinator"]["name"], "api", "{again}");
        assert_ne!(again["coordinator"]["id"], json!(coordinator), "{again}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_user_lists_answers_first_and_is_refused_after() {
        let api = start(Role::Owner).await;
        let mut ws = api.client().await;
        let coordinator = seeded(&api, &mut ws).await;
        let listed = ws
            .ask(json!({"id":3,"type":"list_questions","coordinator":coordinator}))
            .await;
        assert_eq!(listed["type"], "questions", "{listed}");
        let row = &listed["questions"][0];
        assert_eq!(
            (&row["request_id"], &row["status"], &row["asker_session"]),
            (&json!("q1"), &json!("pending"), &json!("w1")),
            "{listed}"
        );
        refused(
            &ws.ask(json!({"id":4,"type":"list_questions","coordinator":"nobody"}))
                .await,
            "not_found",
        );
        refused(
            &ws.ask(json!({"id":5,"type":"answer_question","request_id":"q1"}))
                .await,
            "invalid_answer",
        );
        refused(
            &ws.ask(json!({"id":6,"type":"answer_question","request_id":"q1","text":"a","option":"main"}))
                .await,
            "invalid_answer",
        );
        refused(
            &ws.ask(json!({"id":7,"type":"answer_question","request_id":"none","text":"a"}))
                .await,
            "not_found",
        );
        let answered = ws
            .ask(json!({"id":8,"type":"answer_question","request_id":"q1","option":"main"}))
            .await;
        assert_eq!(answered["type"], "question", "{answered}");
        assert_eq!(answered["question"]["status"], "answered", "{answered}");
        assert_eq!(answered["question"]["answer"], "main", "{answered}");
        assert_eq!(
            answered["question"]["answered_by"]["kind"], "user",
            "{answered}"
        );
        refused(
            &ws.ask(json!({"id":9,"type":"answer_question","request_id":"q1","text":"next"}))
                .await,
            "already_answered",
        );
        refused(
            &ws.ask(json!({"id":10,"type":"dismiss_question","request_id":"q1"}))
                .await,
            "question_closed",
        );
        let pending = ws
            .ask(json!({"id":11,"type":"list_questions","status":"pending"}))
            .await;
        assert_eq!(pending["questions"], json!([]), "{pending}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_viewer_lists_questions_and_is_forbidden_to_answer_or_dismiss() {
        let api = start(Role::Viewer).await;
        let mut ws = api.client().await;
        for (id, kind) in [(1, "answer_question"), (2, "dismiss_question")] {
            let reply = ws
                .ask(json!({"id":id,"type":kind,"request_id":"q1","text":"x"}))
                .await;
            assert_eq!(reply["code"], "forbidden", "{reply}");
        }
        let decline =
            json!({"id":4,"type":"answer_worker_proposal","proposal":"p","answer":"decline"});
        let reply = ws.ask(decline).await;
        assert_eq!(reply["code"], "forbidden", "{reply}");
        let revert = json!({"id":5,"type":"revert_worker_change","change":"h"});
        let reply = ws.ask(revert).await;
        assert_eq!(reply["code"], "forbidden", "{reply}");
        // What the workers run with is a read: only the project is missing.
        let settings = json!({"id":6,"type":"worker_settings","project":"p"});
        let reply = ws.ask(settings).await;
        assert_eq!(reply["reason"], "not_found", "{reply}");
        let listed = ws.ask(json!({"id":3,"type":"list_questions"})).await;
        assert_eq!(listed["type"], "questions", "{listed}");
    }

    /// FR-039: no daemon link message, peer relay kind or MCP tool carries a user-only request.
    #[test]
    fn no_link_message_or_tool_carries_a_user_only_request() {
        let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../micold-core/src/platform");
        let mut sources: Vec<_> = std::fs::read_dir(core.join("protocol"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        sources.push(core.join("mcp").join("peer.rs"));
        sources.push(core.join("mcp").join("tools.rs"));
        for source in sources {
            let text = std::fs::read_to_string(&source).unwrap();
            for name in [
                "AnswerQuestion",
                "AnswerWorkerProposal",
                "answer_worker_proposal",
                "RevertWorkerChange",
                "revert_worker_change",
                "DismissQuestion",
                "dismiss_question",
                "list_questions",
                "ReorderQueueTask",
                "CancelQueueTask",
                "reorder_queue_task",
                "cancel_queue_task",
                "RemoveTaskDependency",
                "remove_task_dependency",
                "DecideTask",
                "decide_task",
                "WithdrawApproval",
                "withdraw_approval",
                "RetryMerge",
                "retry_merge",
                "require_approval",
            ] {
                assert!(!text.contains(name), "{} names {name}", source.display());
            }
        }
    }
}

fn stored(s: &SqlMessageStore, request: &str, coordinator: &str) -> String {
    let message = NewMessage {
        coordinator: coordinator.into(),
        ..question("w1", request)
    };
    match s.insert(message, 1).unwrap() {
        Insert::New(m) => m.id,
        other => panic!("{other:?}"),
    }
}

/// How many message rows one listing of `c1` reads.
fn read_by_a_listing(s: &SqlMessageStore) -> u64 {
    let before = s.rows_read();
    s.list("c1").unwrap();
    s.rows_read() - before
}

#[test]
fn a_listing_reads_only_what_changed_not_the_history() {
    for (dialect, handle, _keep) in dialect_handles() {
        // A PostgreSQL transaction older than everything below stays open throughout.
        let unrelated = (dialect == "postgres").then(|| {
            handle
                .block_on(async {
                    let mut tx = handle.pool().begin().await?;
                    sqlx::query("SELECT pg_current_xact_id()::text")
                        .execute(&mut *tx)
                        .await?;
                    Ok::<_, sqlx::Error>(tx)
                })
                .unwrap()
                .unwrap()
        });
        let s = store(&handle);
        let ids: Vec<String> = (0..40)
            .map(|n| stored(&s, &format!("r{n}"), "c1"))
            .collect();
        let acked = StatePatch {
            acked_at: Some(5),
            ..Default::default()
        };
        s.mark(&ids, &acked).unwrap();
        assert_eq!(s.list("c1").unwrap().len(), 40, "{dialect}");
        assert_eq!(read_by_a_listing(&s), 0, "{dialect}: nothing changed");

        // Written beside this store: a new message, a mark, and the message itself.
        let other = store(&handle);
        stored(&other, "late", "c1");
        stored(&other, "elsewhere", "c2");
        let listed = StatePatch {
            listed_at: Some(9),
            ..Default::default()
        };
        assert!(other.patch(&ids[3], &listed).unwrap(), "{dialect}");
        handle
            .block_on(async {
                sqlx::query("UPDATE messages SET to_session = 'w2' WHERE id = $1")
                    .bind(ids[7].clone())
                    .execute(handle.pool())
                    .await
            })
            .unwrap()
            .unwrap();
        assert_eq!(read_by_a_listing(&s), 4, "{dialect}: the changed rows");
        assert_eq!(
            s.list("c1").unwrap(),
            store(&handle).list("c1").unwrap(),
            "{dialect}: as a store that reads everything has it"
        );
        assert_eq!(s.list("c2").unwrap().len(), 1, "{dialect}");
        if let Some(tx) = unrelated {
            handle.block_on(tx.commit()).unwrap().unwrap();
        }
    }
}

/// On PostgreSQL a transaction that took its number first can commit last.
#[test]
fn a_write_that_commits_after_a_later_one_is_read() {
    for (dialect, handle, _keep) in dialect_handles() {
        // SQLite has one writer at a time.
        if dialect != "postgres" {
            continue;
        }
        let s = store(&handle);
        let (early, later) = (stored(&s, "a", "c1"), stored(&s, "b", "c1"));
        s.list("c1").unwrap();
        let mark = "UPDATE message_state SET acked_at = 7 WHERE message_id = $1";
        let open = handle
            .block_on(async {
                let mut tx = handle.pool().begin().await?;
                sqlx::query(mark).bind(early).execute(&mut *tx).await?;
                Ok::<_, sqlx::Error>(tx)
            })
            .unwrap()
            .unwrap();
        let acked = StatePatch {
            acked_at: Some(8),
            ..Default::default()
        };
        assert!(s.patch(&later, &acked).unwrap());
        assert_eq!(s.list("c1").unwrap()[1].1.acked_at, Some(8));
        handle.block_on(open.commit()).unwrap().unwrap();
        assert_eq!(s.list("c1").unwrap()[0].1.acked_at, Some(7));
    }
}
